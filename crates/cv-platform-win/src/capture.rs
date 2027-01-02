use cv_core::{Frame, OutputInfo};
use cv_magnifier::{CaptureError, CaptureSource, perf};
use windows::{
    core::Interface,
    Win32::Graphics::{
        Direct3D::D3D_DRIVER_TYPE_HARDWARE,
        Direct3D11::{
            D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
            D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
            D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
        },
        Dxgi::{
            Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
            IDXGIAdapter, IDXGIDevice, IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication, DXGI_ERROR_ACCESS_LOST,
            DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_UNSUPPORTED, DXGI_ERROR_WAIT_TIMEOUT,
            DXGI_OUTDUPL_FRAME_INFO,
        },
    },
};

struct D3dCtx {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
}

pub struct Capturer {
    ctx: D3dCtx,
    /// `None` after `recreate` released a lost duplication and could not make a new one.
    duplication: Option<IDXGIOutputDuplication>,
    staging: ID3D11Texture2D,
    width: u32,
    height: u32,
    output_idx: u32,
}

impl Capturer {
    /// Creates the D3D11 device and duplicates output `output_idx`. Call it on the thread that
    /// will use the capturer (the factory passed to `cv_magnifier::spawn_capture`).
    pub fn new_for_output(output_idx: u32) -> Result<Self, CaptureError> {
        Self::create(output_idx).map_err(capture_error)
    }

    fn create(output_idx: u32) -> windows::core::Result<Self> {
        let ctx = create_device()?;
        let (duplication, width, height) = create_duplication(&ctx.device, output_idx)?;
        let staging = create_staging(&ctx.device, width, height)?;
        Ok(Self { ctx, duplication: Some(duplication), staging, width, height, output_idx })
    }

    /// Returns `None` on timeout (no new frame yet), `Err` on device loss.
    fn acquire(&mut self, timeout_ms: u32) -> windows::core::Result<Option<Frame>> {
        // No duplication: the last rebuild failed, so report it lost and let the loop retry.
        let Some(duplication) = &self.duplication else {
            return Err(DXGI_ERROR_ACCESS_LOST.into());
        };
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource = None;

            match duplication.AcquireNextFrame(timeout_ms, &mut info, &mut resource) {
                Ok(_) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
                Err(e) => return Err(e),
            }

            // Zero means only the pointer changed (DXGI_OUTDUPL_FRAME_INFO); the copy below is
            // made all the same (STATUS Finding 4), and 5.5a counts the two apart.
            let image = info.LastPresentTime != 0;
            let timer = perf::start();
            let texture: ID3D11Texture2D = resource.unwrap().cast()?;
            // A copy between two sizes does nothing and reports nothing: the picture would be black.
            // A monitor turned to portrait gives its picture unturned (ADR 0080).
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut desc);
            if (desc.Width, desc.Height) != (self.width, self.height) {
                let text = format!(
                    "the picture is {}x{} and the monitor {}x{}",
                    desc.Width, desc.Height, self.width, self.height
                );
                return Err(windows::core::Error::new(DXGI_ERROR_UNSUPPORTED, text));
            }
            self.ctx.context.CopyResource(&self.staging, &texture);
            let data = read_staging(&self.ctx.context, &self.staging, self.width, self.height)?;
            perf::captured(timer, image);
            duplication.ReleaseFrame()?;

            Ok(Some(Frame { width: self.width, height: self.height, data, output: self.output_idx }))
        }
    }

    /// Switch to capturing a different output (monitor). Recreates duplication + staging.
    ///
    /// If the device's factory is no longer current (a display was added or removed), the
    /// device is rebuilt first: the old one can still list the outputs as they were (ADR 0009).
    /// So it is when there is no duplication: `recreate` has just failed. Nothing is replaced unless the whole switch worked, so on error the capturer keeps its
    /// current output.
    fn duplicate(&mut self, idx: u32) -> windows::core::Result<()> {
        let new_device = self.duplication.is_none() || device_is_stale(&self.ctx.device);
        let fresh = if new_device { Some(create_device()?) } else { None };
        let device = fresh.as_ref().map_or(&self.ctx.device, |ctx| &ctx.device);
        let (duplication, width, height) = create_duplication(device, idx)?;
        let staging = create_staging(device, width, height)?;
        if let Some(ctx) = fresh {
            self.ctx = ctx;
        }
        self.duplication = Some(duplication);
        self.staging = staging;
        self.width = width;
        self.height = height;
        self.output_idx = idx;
        Ok(())
    }

    /// Rebuilds device, duplication and staging for the current output. The old duplication is
    /// released first: after `DXGI_ERROR_ACCESS_LOST` the docs say to release it before
    /// creating a new one, and `DuplicateOutput` fails with `E_INVALIDARG` while this process
    /// still duplicates the output.
    fn recreate(&mut self) -> windows::core::Result<()> {
        self.duplication = None;
        *self = Self::create(self.output_idx)?;
        Ok(())
    }
}

impl CaptureSource for Capturer {
    fn next_frame(&mut self, timeout_ms: u32) -> Result<Option<Frame>, CaptureError> {
        self.acquire(timeout_ms).map_err(capture_error)
    }

    fn switch_output(&mut self, idx: u32) -> Result<(), CaptureError> {
        self.duplicate(idx).map_err(capture_error)
    }

    /// Rebuilds the device and the duplication whatever the error was.
    fn reconnect(&mut self) -> Result<(), CaptureError> {
        self.recreate().map_err(capture_error)
    }
}

fn capture_error(e: windows::core::Error) -> CaptureError {
    let message = e.to_string();
    match e.code() {
        DXGI_ERROR_ACCESS_LOST => CaptureError::AccessLost(message),
        DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET => CaptureError::DeviceLost(message),
        _ => CaptureError::Other(message),
    }
}

/// Enumerate all monitors attached to the primary adapter.
/// Returns one `OutputInfo` per active output, in DXGI output order, and never an empty list.
pub fn enumerate_outputs() -> Vec<OutputInfo> {
    // Always have at least one entry so callers never see an empty list.
    try_enumerate_outputs()
        .unwrap_or_else(|| vec![OutputInfo { idx: 0, left: 0, top: 0, width: 1920, height: 1080 }])
}

/// Like [`enumerate_outputs`], but `None` when no device, adapter or attached output could be
/// read. While the system reconfigures the displays that can happen, and the made-up output of
/// `enumerate_outputs` must not reach the magnifier then (ADR 0009).
pub(crate) fn try_enumerate_outputs() -> Option<Vec<OutputInfo>> {
    unsafe {
        let ctx = create_device().ok()?;
        let dxgi: IDXGIDevice = ctx.device.cast().ok()?;
        let adapter = dxgi.GetAdapter().ok()?;

        let mut result = Vec::new();
        let mut idx = 0u32;
        loop {
            let output = match adapter.EnumOutputs(idx) {
                Ok(o)  => o,
                Err(_) => break,
            };
            if let Ok(desc) = output.GetDesc()
                && desc.AttachedToDesktop.as_bool()
            {
                let r = desc.DesktopCoordinates;
                result.push(OutputInfo {
                    idx,
                    left:   r.left,
                    top:    r.top,
                    width:  (r.right  - r.left) as u32,
                    height: (r.bottom - r.top)  as u32,
                });
            }
            idx += 1;
        }

        if result.is_empty() { None } else { Some(result) }
    }
}

/// The adapter capture uses: the one `D3D11CreateDevice` picks by default (the primary).
pub(crate) fn primary_adapter() -> windows::core::Result<IDXGIAdapter> {
    let ctx = create_device()?;
    let dxgi: IDXGIDevice = ctx.device.cast()?;
    unsafe { dxgi.GetAdapter() }
}

fn create_device() -> windows::core::Result<D3dCtx> {
    unsafe {
        let mut device = None;
        let mut context = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            windows::Win32::Foundation::HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        Ok(D3dCtx { device: device.unwrap(), context: context.unwrap() })
    }
}

/// True when the factory the device came from is no longer current (`IDXGIFactory1::IsCurrent`),
/// or cannot be asked: a new device is then the safe choice.
fn device_is_stale(device: &ID3D11Device) -> bool {
    let factory = || -> windows::core::Result<IDXGIFactory1> {
        let dxgi: IDXGIDevice = device.cast()?;
        unsafe { dxgi.GetAdapter()?.GetParent::<IDXGIFactory1>() }
    };
    match factory() {
        Ok(f) => !unsafe { f.IsCurrent() }.as_bool(),
        Err(_) => true,
    }
}

fn create_duplication(
    device: &ID3D11Device,
    output_idx: u32,
) -> windows::core::Result<(IDXGIOutputDuplication, u32, u32)> {
    unsafe {
        let dxgi: IDXGIDevice = device.cast()?;
        let adapter = dxgi.GetAdapter()?;
        let output = adapter.EnumOutputs(output_idx)?;
        let output1: IDXGIOutput1 = output.cast()?;
        let dup = output1.DuplicateOutput(device)?;
        let desc = dup.GetDesc();
        Ok((dup, desc.ModeDesc.Width, desc.ModeDesc.Height))
    }
}

fn create_staging(
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> windows::core::Result<ID3D11Texture2D> {
    unsafe {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut tex = None;
        device.CreateTexture2D(&desc, None, Some(&mut tex))?;
        Ok(tex.unwrap())
    }
}

fn read_staging(
    ctx: &ID3D11DeviceContext,
    staging: &ID3D11Texture2D,
    width: u32,
    height: u32,
) -> windows::core::Result<Vec<u8>> {
    unsafe {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        ctx.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;

        let row_pitch = mapped.RowPitch as usize;
        let w = width as usize;
        let h = height as usize;
        let mut data = vec![0u8; w * h * 4];
        let src = std::slice::from_raw_parts(mapped.pData as *const u8, row_pitch * h);

        for row in 0..h {
            let src_row = &src[row * row_pitch..row * row_pitch + w * 4];
            let dst_row = &mut data[row * w * 4..(row + 1) * w * 4];
            dst_row.copy_from_slice(src_row);
        }

        ctx.Unmap(staging, 0);
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows::Win32::Graphics::Direct3D11::D3D11_USAGE_DEFAULT;

    /// Cost of the capture copy at 3840x2160 (roadmap 5.5a): the same `CopyResource`, `Map` and
    /// row copy `acquire` does for every frame, from a GPU texture of the desktop's format. Needs
    /// a D3D11 adapter and no monitor, so it is ignored by `cargo test`. Run with
    /// `cargo test --release -p cv-platform-win bench_readback_4k -- --ignored --nocapture`,
    /// with the GPU idle.
    #[test]
    #[ignore]
    fn bench_readback_4k() {
        const W: u32 = 3840;
        const H: u32 = 2160;
        const FRAMES: u32 = 100;

        let ctx = create_device().expect("D3D11 device");
        let staging = create_staging(&ctx.device, W, H).expect("staging texture");
        let source = {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: W,
                Height: H,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                ..Default::default()
            };
            let mut tex = None;
            unsafe { ctx.device.CreateTexture2D(&desc, None, Some(&mut tex)) }.expect("source texture");
            tex.unwrap()
        };

        let one = || {
            unsafe { ctx.context.CopyResource(&staging, &source) };
            read_staging(&ctx.context, &staging, W, H).expect("read_staging")
        };
        for _ in 0..5 {
            one();
        }

        let (mut total, mut max) = (Duration::ZERO, Duration::ZERO);
        for _ in 0..FRAMES {
            let t = Instant::now();
            let frame = one();
            let d = t.elapsed();
            assert_eq!(frame.len(), (W * H * 4) as usize);
            total += d;
            max = max.max(d);
        }
        println!("{W}x{H} frame, {} MB", W * H * 4 / 1_000_000);
        println!(
            "CopyResource + Map + row copy: avg {:.2} ms, max {:.2} ms",
            total.as_secs_f64() * 1000.0 / FRAMES as f64,
            max.as_secs_f64() * 1000.0,
        );
    }
}
