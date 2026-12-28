use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

use cv_core::screen_text::TextScene;

use crate::{
    magnifier::{LayerView, Renderer, Uniforms},
    text_layer::{TextLayer, make_layer},
};

/// shader.wgsl with the cleanEdge port (MIT, see clean_edge.wgsl) appended. WGSL has no `#include`.
const SHADER: &str = concat!(include_str!("shader.wgsl"), "\n", include_str!("clean_edge.wgsl"));

/// Size of the `Uniforms` struct in shader.wgsl.
const UNIFORM_SIZE: u64 = 160;

#[allow(dead_code)] // fields kept alive for GPU resource lifetime
pub struct WgpuState {
    pub device:     wgpu::Device,
    pub queue:      wgpu::Queue,
    surface:        wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    pipeline:       wgpu::RenderPipeline,
    frame_tex:      wgpu::Texture,
    frame_view:     wgpu::TextureView,
    sampler:        wgpu::Sampler,
    uniform_buf:    wgpu::Buffer,
    bgl:            wgpu::BindGroupLayout,
    bind_group:     wgpu::BindGroup,
    /// The pointer mask (ADR 0010), R8: 255 where the pointer is drawn. 1x1 and empty until the
    /// first shape arrives.
    mask_tex:       wgpu::Texture,
    mask_view:      wgpu::TextureView,
    /// Redrawn text (ADR 0062); `None` until the first scene.
    text:           Option<TextLayer>,
    /// The text layer, or a single empty pixel while there is none.
    layer_view:     wgpu::TextureView,
    /// The pan window's surface (ADR 0011) on the same device, or `None` when it could not be
    /// made: the magnifier then never pans.
    pan:            Option<PanSurface>,
    pub tex_w:      u32,
    pub tex_h:      u32,
}

/// The pan window's side of the renderer: its own surface, uniforms and bind group over the
/// shared frame and mask textures and pipeline (ADR 0011).
struct PanSurface {
    surface:     wgpu::Surface<'static>,
    config:      wgpu::SurfaceConfiguration,
    /// False until `resize_pan` configures it: the window is only sized once a docked layout is
    /// applied, and `get_current_texture` panics on a surface that was never configured.
    configured:  bool,
    uniform_buf: wgpu::Buffer,
    bind_group:  wgpu::BindGroup,
}

impl WgpuState {
    /// # Safety
    /// `display` and `window`, and the handles of the pan window in `pan`, must be valid, and
    /// must stay valid until this `WgpuState` is dropped (wgpu
    /// `SurfaceTargetUnsafe::RawHandle`).
    pub unsafe fn new(
        display: RawDisplayHandle,
        window: RawWindowHandle,
        pan: (RawDisplayHandle, RawWindowHandle),
        win_w: u32,
        win_h: u32,
        tex_w: u32,
        tex_h: u32,
    ) -> Self {
        pollster::block_on(Self::init(display, window, pan, win_w, win_h, tex_w, tex_h))
    }

    async fn init(
        display: RawDisplayHandle,
        window: RawWindowHandle,
        pan: (RawDisplayHandle, RawWindowHandle),
        win_w: u32,
        win_h: u32,
        tex_w: u32,
        tex_h: u32,
    ) -> Self {
        let instance = dx12_instance();

        // SAFETY: the caller of `new` keeps both handles valid for the surface's lifetime.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(display),
                raw_window_handle:  window,
            })
        }
        .expect("create_surface_unsafe failed");

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference:       wgpu::PowerPreference::HighPerformance,
                compatible_surface:     Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets:    false,
            })
            .await
            .expect("No DX12 adapter found");

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label:              Some("cv-magnifier"),
                required_features:  wgpu::Features::empty(),
                required_limits:    wgpu::Limits::default(),
                memory_hints:       wgpu::MemoryHints::default(),
                ..Default::default()
            })
            .await
            .expect("request_device failed");

        // Prefer Bgra8Unorm — matches DXGI capture format exactly, no swizzle.
        let caps = surface.get_capabilities(&adapter);
        let surface_format = caps
            .formats
            .iter()
            .find(|&&f| f == wgpu::TextureFormat::Bgra8Unorm)
            .copied()
            .unwrap_or(caps.formats[0]);

        let surface_config = wgpu::SurfaceConfiguration {
            usage:                          wgpu::TextureUsages::RENDER_ATTACHMENT,
            format:                         surface_format,
            width:                          win_w.max(1),
            height:                         win_h.max(1),
            present_mode:                   wgpu::PresentMode::Fifo,
            alpha_mode:                     caps.alpha_modes[0],
            view_formats:                   vec![],
            desired_maximum_frame_latency:  2,
            // sRGB for Bgra8Unorm, as before wgpu 30 added the field.
            color_space:                    wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &surface_config);

        let (pipeline, bgl) = Self::make_pipeline(&device, SHADER, surface_format);
        let (frame_tex, frame_view) = Self::make_frame_texture(&device, tex_w, tex_h);
        let sampler = Self::make_sampler(&device);
        let uniform_buf = Self::make_uniform_buf(&device);
        let (mask_tex, mask_view) = Self::make_mask_texture(&device, 1, 1);
        let layer_view = Self::make_no_layer(&device);
        let bind_group =
            Self::make_bind_group(&device, &bgl, &frame_view, &sampler, &uniform_buf, &mask_view, &layer_view);

        // SAFETY: the caller of `new` keeps the pan handles valid for the surface's lifetime.
        let pan = unsafe {
            Self::make_pan_surface(
                &instance, &adapter, &device, pan, surface_format,
                &bgl, &frame_view, &sampler, &mask_view, &layer_view,
            )
        };

        Self {
            device, queue, surface, surface_config,
            pipeline, frame_tex, frame_view, sampler,
            uniform_buf, bgl, bind_group,
            mask_tex, mask_view,
            text: None, layer_view,
            pan,
            tex_w, tex_h,
        }
    }

    /// The pan window's surface on the existing device (ADR 0011). Not configured yet. `None`,
    /// with one `[pan]` line, if the window can't take a surface or the surface can't draw in the
    /// panel's format (the pipeline is built for that one).
    ///
    /// # Safety
    /// `pan` must be valid until the returned surface is dropped.
    #[allow(clippy::too_many_arguments)]
    unsafe fn make_pan_surface(
        instance:   &wgpu::Instance,
        adapter:    &wgpu::Adapter,
        device:     &wgpu::Device,
        pan:        (RawDisplayHandle, RawWindowHandle),
        format:     wgpu::TextureFormat,
        bgl:        &wgpu::BindGroupLayout,
        frame_view: &wgpu::TextureView,
        sampler:    &wgpu::Sampler,
        mask_view:  &wgpu::TextureView,
        layer_view: &wgpu::TextureView,
    ) -> Option<PanSurface> {
        // SAFETY: forwarded from the caller.
        let surface = match unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(pan.0),
                raw_window_handle:  pan.1,
            })
        } {
            Ok(surface) => surface,
            Err(e) => {
                eprintln!("[pan] no surface for the pan window, panning is off: {e}");
                return None;
            }
        };
        let caps = surface.get_capabilities(adapter);
        if !caps.formats.contains(&format) || caps.alpha_modes.is_empty() {
            eprintln!("[pan] the pan surface cannot draw in {format:?}, panning is off");
            return None;
        }
        let config = wgpu::SurfaceConfiguration {
            usage:                          wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width:                          1,
            height:                         1,
            present_mode:                   wgpu::PresentMode::Fifo,
            alpha_mode:                     caps.alpha_modes[0],
            view_formats:                   vec![],
            desired_maximum_frame_latency:  2,
            color_space:                    wgpu::SurfaceColorSpace::Auto,
        };
        let uniform_buf = Self::make_uniform_buf(device);
        let bind_group =
            Self::make_bind_group(device, bgl, frame_view, sampler, &uniform_buf, mask_view, layer_view);
        Some(PanSurface { surface, config, configured: false, uniform_buf, bind_group })
    }

    /// Makes both bind groups again over the current frame, mask and layer textures; a bind group holds
    /// the views it was made with.
    fn rebuild_bind_groups(&mut self) {
        self.bind_group = Self::make_bind_group(
            &self.device, &self.bgl, &self.frame_view, &self.sampler, &self.uniform_buf, &self.mask_view,
            &self.layer_view,
        );
        if let Some(pan) = &mut self.pan {
            pan.bind_group = Self::make_bind_group(
                &self.device, &self.bgl, &self.frame_view, &self.sampler, &pan.uniform_buf, &self.mask_view,
                &self.layer_view,
            );
        }
    }

    /// The magnify pipeline and its bind group layout, rendering into `format`. `source` is
    /// [`SHADER`], but for a test.
    fn make_pipeline(
        device: &wgpu::Device,
        source: &str,
        format: wgpu::TextureFormat,
    ) -> (wgpu::RenderPipeline, wgpu::BindGroupLayout) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label:  Some("magnify"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label:   Some("magnify-bgl"),
            entries: &[
                // binding 0 — Uniforms (160 bytes: crop + modes + cursor + edge threshold + pointer + mark + sharpen + defringe + text layer)
                wgpu::BindGroupLayoutEntry {
                    binding:    0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty:                 wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size:   wgpu::BufferSize::new(UNIFORM_SIZE),
                    },
                    count: None,
                },
                // binding 1 — frame texture
                wgpu::BindGroupLayoutEntry {
                    binding:    1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type:    wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled:   false,
                    },
                    count: None,
                },
                // binding 2 — bilinear sampler
                wgpu::BindGroupLayoutEntry {
                    binding:    2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty:         wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count:      None,
                },
                // binding 3 — pointer mask texture (R8)
                wgpu::BindGroupLayoutEntry {
                    binding:    3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type:    wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled:   false,
                    },
                    count: None,
                },
                // binding 4 — text layer texture (RGBA8)
                wgpu::BindGroupLayoutEntry {
                    binding:    4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type:    wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled:   false,
                    },
                    count: None,
                },
            ],
        });

        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label:              Some("magnify-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size:     0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label:  Some("magnify"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module:              &shader,
                entry_point:         Some("vs"),
                buffers:             &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module:      &shader,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend:      Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive:     wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample:   wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache:          None,
        });

        (pipeline, bgl)
    }

    fn make_sampler(device: &wgpu::Device) -> wgpu::Sampler {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label:           Some("magnify-sampler"),
            address_mode_u:  wgpu::AddressMode::ClampToEdge,
            address_mode_v:  wgpu::AddressMode::ClampToEdge,
            mag_filter:      wgpu::FilterMode::Linear,
            min_filter:      wgpu::FilterMode::Linear,
            ..Default::default()
        })
    }

    fn make_uniform_buf(device: &wgpu::Device) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label:              Some("uniforms"),
            size:               UNIFORM_SIZE,
            usage:              wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn make_frame_texture(device: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label:           Some("frame-tex"),
            size:            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count:    1,
            dimension:       wgpu::TextureDimension::D2,
            format:          wgpu::TextureFormat::Bgra8Unorm,
            usage:           wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats:    &[],
        });
        let view = tex.create_view(&Default::default());
        (tex, view)
    }

    fn make_mask_texture(device: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label:           Some("pointer-mask"),
            size:            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count:    1,
            dimension:       wgpu::TextureDimension::D2,
            format:          wgpu::TextureFormat::R8Unorm,
            usage:           wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats:    &[],
        });
        let view = tex.create_view(&Default::default());
        (tex, view)
    }

    /// The single empty pixel that stands in for the text layer.
    fn make_no_layer(device: &wgpu::Device) -> wgpu::TextureView {
        make_layer(device, 1, 1).create_view(&Default::default())
    }

    fn make_bind_group(
        device:      &wgpu::Device,
        bgl:         &wgpu::BindGroupLayout,
        frame_view:  &wgpu::TextureView,
        sampler:     &wgpu::Sampler,
        uniform_buf: &wgpu::Buffer,
        mask_view:   &wgpu::TextureView,
        layer_view:  &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label:   Some("magnify-bg"),
            layout:  bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(frame_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(mask_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(layer_view) },
            ],
        })
    }

    /// Replace the frame texture with one of a new size.
    /// Called when switching to a monitor with different resolution.
    pub fn recreate_frame_texture(&mut self, w: u32, h: u32) {
        let (frame_tex, frame_view) = Self::make_frame_texture(&self.device, w, h);
        self.frame_tex  = frame_tex;
        self.frame_view = frame_view;
        self.tex_w = w;
        self.tex_h = h;
        self.rebuild_bind_groups();
    }

    /// Put a pointer mask (`w * h` bytes, top-down) in the mask texture, replacing the texture
    /// first when the size differs. `write_texture` has no row alignment rule (wgpu-types
    /// `COPY_BYTES_PER_ROW_ALIGNMENT` is for buffer copies), so rows are `w` bytes.
    pub fn upload_pointer_mask(&mut self, data: &[u8], w: u32, h: u32) {
        if data.len() != w as usize * h as usize || w == 0 || h == 0 { return; }
        if (self.mask_tex.width(), self.mask_tex.height()) != (w, h) {
            let (mask_tex, mask_view) = Self::make_mask_texture(&self.device, w, h);
            self.mask_tex  = mask_tex;
            self.mask_view = mask_view;
            self.rebuild_bind_groups();
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture:   &self.mask_tex,
                mip_level: 0,
                origin:    wgpu::Origin3d::ZERO,
                aspect:    wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset:         0,
                bytes_per_row:  Some(w),
                rows_per_image: None,
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }

    /// Reconfigure the surface after a window resize.
    pub fn resize(&mut self, new_w: u32, new_h: u32) {
        let w = new_w.max(16);
        let h = new_h.max(16);
        self.surface_config.width  = w;
        self.surface_config.height = h;
        self.surface.configure(&self.device, &self.surface_config);
    }

    /// Upload a new BGRA8 top-down frame to the GPU texture.
    /// Silently skips if dimensions don't match the texture.
    pub fn upload_frame(&self, data: &[u8], w: u32, h: u32) {
        if w != self.tex_w || h != self.tex_h { return; }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture:   &self.frame_tex,
                mip_level: 0,
                origin:    wgpu::Origin3d::ZERO,
                aspect:    wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset:         0,
                bytes_per_row:  Some(w * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }

    /// Write all uniforms to the 160-byte buffer; see `uniform_bytes` for the layout.
    pub fn write_uniforms(&self, u: &Uniforms) {
        self.queue.write_buffer(&self.uniform_buf, 0, &uniform_bytes(u));
    }

    /// Puts a scene's masks on the GPU, in place of the last scene's (ADR 0062).
    pub fn upload_text(&mut self, scene: &TextScene) {
        let text = self.text.get_or_insert_with(|| TextLayer::new(&self.device));
        text.upload(&self.device, &self.queue, &self.sampler, scene);
    }

    /// Draws the uploaded scene into the text layer, which is made as big as the window first.
    pub fn draw_text(&mut self, view: &LayerView) {
        let Some(text) = &mut self.text else { return };
        let resized = text.resize(&self.device, view.window);
        let mut enc = self.device.create_command_encoder(&Default::default());
        text.encode(&self.queue, &mut enc, view);
        self.queue.submit([enc.finish()]);
        if let Some(layer_view) = resized {
            self.layer_view = layer_view;
            self.rebuild_bind_groups();
        }
    }

    /// Frees the atlas and the layer.
    pub fn free_text(&mut self) {
        let Some(text) = &mut self.text else { return };
        text.free();
        self.layer_view = Self::make_no_layer(&self.device);
        self.rebuild_bind_groups();
    }

    /// Reconfigure the pan surface for the pan window's size (ADR 0011). Does nothing without a
    /// pan surface.
    pub fn resize_pan(&mut self, new_w: u32, new_h: u32) {
        let Some(pan) = &mut self.pan else { return };
        pan.config.width  = new_w.max(1);
        pan.config.height = new_h.max(1);
        pan.surface.configure(&self.device, &pan.config);
        pan.configured = true;
    }

    /// Write the pan window's uniforms; see `uniform_bytes` for the layout.
    pub fn write_pan_uniforms(&self, u: &Uniforms) {
        if let Some(pan) = &self.pan {
            self.queue.write_buffer(&pan.uniform_buf, 0, &uniform_bytes(u));
        }
    }

    /// Draw and present the pan window. False on a surface error, or when there is no configured
    /// pan surface (caller should call `resize_pan` to recover).
    pub fn render_pan(&self) -> bool {
        match &self.pan {
            Some(pan) if pan.configured => self.present(&pan.surface, &pan.bind_group),
            _ => false,
        }
    }

    /// Execute the render pass and present.
    /// Returns false on surface error (caller should call resize to recover).
    pub fn render(&self) -> bool {
        self.present(&self.surface, &self.bind_group)
    }

    /// One pass into `surface`'s next texture, then present.
    fn present(&self, surface: &wgpu::Surface<'static>, bind_group: &wgpu::BindGroup) -> bool {
        let output = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(o) | wgpu::CurrentSurfaceTexture::Suboptimal(o) => o,
            other => {
                eprintln!("[render] surface error: {other:?}");
                return false;
            }
        };

        let view = output.texture.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        encode_pass(&mut enc, &view, &self.pipeline, bind_group);
        self.queue.submit([enc.finish()]);
        self.queue.present(output);
        true
    }
}

impl Renderer for WgpuState {
    fn frame_size(&self) -> (u32, u32) {
        (self.tex_w, self.tex_h)
    }

    fn resize(&mut self, width: u32, height: u32) {
        WgpuState::resize(self, width, height);
    }

    fn recreate_frame_texture(&mut self, width: u32, height: u32) {
        WgpuState::recreate_frame_texture(self, width, height);
    }

    fn upload_frame(&mut self, data: &[u8], width: u32, height: u32) {
        WgpuState::upload_frame(self, data, width, height);
    }

    fn upload_pointer_mask(&mut self, data: &[u8], width: u32, height: u32) {
        WgpuState::upload_pointer_mask(self, data, width, height);
    }

    fn write_uniforms(&mut self, u: &Uniforms) {
        WgpuState::write_uniforms(self, u);
    }

    fn upload_text(&mut self, scene: &TextScene) {
        WgpuState::upload_text(self, scene);
    }

    fn draw_text(&mut self, view: &LayerView) {
        WgpuState::draw_text(self, view);
    }

    fn free_text(&mut self) {
        WgpuState::free_text(self);
    }

    fn render(&mut self) -> bool {
        WgpuState::render(self)
    }

    fn pan_available(&self) -> bool {
        self.pan.is_some()
    }

    fn resize_pan(&mut self, width: u32, height: u32) {
        WgpuState::resize_pan(self, width, height);
    }

    fn write_pan_uniforms(&mut self, u: &Uniforms) {
        WgpuState::write_pan_uniforms(self, u);
    }

    fn render_pan(&mut self) -> bool {
        WgpuState::render_pan(self)
    }
}

/// A DX12-only instance. FXC is set explicitly: wgpu 30's default picks DXC when
/// `dxcompiler.dll` is on the PATH, so the compiler would differ between machines.
fn dx12_instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        backend_options: wgpu::BackendOptions {
            dx12: wgpu::Dx12BackendOptions {
                shader_compiler: wgpu::Dx12Compiler::Fxc,
                ..Default::default()
            },
            ..Default::default()
        },
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}

/// The uniform buffer contents; layout matches `Uniforms` in shader.wgsl (the `vec4`s sit
/// on 16-byte offsets).
fn uniform_bytes(u: &Uniforms) -> [u8; UNIFORM_SIZE as usize] {
    let mut bytes = [0u8; UNIFORM_SIZE as usize];
    let mut put = |at: usize, v: [u8; 4]| bytes[at..at + 4].copy_from_slice(&v);
    for (i, f) in u.crop.iter().enumerate() {
        put(i * 4, f.to_ne_bytes());
    }
    put(16, u.color_mode.to_ne_bytes());
    put(20, u.interp_mode.to_ne_bytes());
    put(24, u.cursor_x.to_ne_bytes());
    put(28, u.cursor_y.to_ne_bytes());
    put(32, u.edge_threshold.to_ne_bytes());
    let p = &u.pointer;
    put(36, p.kind.to_ne_bytes());
    put(40, p.mask.0.to_ne_bytes());
    put(44, p.mask.1.to_ne_bytes());
    put(48, p.hotspot.0.to_ne_bytes());
    put(52, p.hotspot.1.to_ne_bytes());
    put(56, p.size.to_ne_bytes());
    put(60, p.outline.to_ne_bytes());
    for (i, f) in p.fill.iter().enumerate() {
        put(64 + i * 4, f.to_ne_bytes());
    }
    for (i, f) in p.outline_colour.iter().enumerate() {
        put(80 + i * 4, f.to_ne_bytes());
    }
    let m = &u.mark;
    for (i, f) in m.rect.iter().enumerate() {
        put(96 + i * 4, f.to_ne_bytes());
    }
    for (i, f) in m.colour.iter().enumerate() {
        put(112 + i * 4, f.to_ne_bytes());
    }
    put(128, m.style.to_ne_bytes());
    put(132, m.thickness.to_ne_bytes());
    put(136, u.sharpen.to_ne_bytes());
    put(140, u.defringe.to_ne_bytes());
    put(144, u.text_layer.to_ne_bytes());
    bytes
}

/// One fullscreen-quad pass into `view`.
fn encode_pass(
    enc:        &mut wgpu::CommandEncoder,
    view:       &wgpu::TextureView,
    pipeline:   &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
) {
    let mut rpass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("magnify-pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice:    None,
            resolve_target: None,
            ops: wgpu::Operations {
                load:  wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes:         None,
        occlusion_query_set:      None,
        multiview_mask:           None,
    });
    rpass.set_pipeline(pipeline);
    rpass.set_bind_group(0, bind_group, &[]);
    rpass.draw(0..6, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::magnifier::{CURSOR_HIDDEN, MarkDraw, POINTER_NONE, POINTER_SHAPE, PointerDraw};
    use cv_core::{
        Frame, HighlightStyle, OutputInfo, ScreenRect,
        screen_text::{GlyphMask, PlacedGlyph, PlacedRun, same_pixels},
    };
    use std::{sync::Arc, time::Instant};
    use wgpu::naga;

    /// wgpu only validates the shader when the pipeline is created at runtime; this catches errors in `cargo test`.
    #[test]
    fn shader_parses_and_validates() {
        let module = naga::front::wgsl::parse_str(SHADER)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
    }

    #[test]
    fn uniform_size_matches_the_shader_struct() {
        let module = naga::front::wgsl::parse_str(SHADER).unwrap();
        let ty = module.types.iter()
            .find(|(_, t)| t.name.as_deref() == Some("Uniforms"))
            .expect("Uniforms struct in shader.wgsl");
        match ty.1.inner {
            naga::TypeInner::Struct { span, .. } => assert_eq!(span as u64, UNIFORM_SIZE),
            ref other => panic!("Uniforms is not a struct: {other:?}"),
        }
    }

    #[test]
    fn the_outline_limit_matches_the_shader() {
        let line = SHADER
            .lines()
            .find(|l| l.starts_with("const MAX_OUTLINE"))
            .expect("MAX_OUTLINE in shader.wgsl");
        let value: f32 = line
            .split('=')
            .nth(1)
            .and_then(|v| v.trim().trim_end_matches(';').parse().ok())
            .expect("MAX_OUTLINE is an integer literal");
        assert_eq!(value, cv_core::POINTER_OUTLINE_MAX);
    }

    /// The size the two mode benches draw at: 3840x2160, or `CV_BENCH_SIZE`, such as `2560x1440`
    /// (ADR 0069 judges redrawn text at the monitor's own size).
    fn bench_size() -> (u32, u32) {
        let Ok(size) = std::env::var("CV_BENCH_SIZE") else { return (3840, 2160) };
        let sides = size.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
        sides.unwrap_or_else(|| panic!("CV_BENCH_SIZE is not like 2560x1440: {size}"))
    }

    /// GPU cost of each interpolation mode at 3840x2160, or at `CV_BENCH_SIZE` (roadmap 1.9). Needs a GPU, so it is
    /// ignored by `cargo test`. Run with
    /// `cargo test --release -p cv-magnifier bench_modes_4k -- --ignored --nocapture`.
    ///
    /// Wall-clock time over many submitted frames, so it compares modes on one GPU rather than
    /// giving absolute GPU time. cleanEdge branches on content, so three frames are used:
    /// flat (no edges), stripes (hard diagonal edges) and noise (no two texels alike).
    #[test]
    #[ignore]
    fn bench_modes_4k() {
        let (w, h) = bench_size();
        const FRAMES: u32 = 300;

        let Some((device, queue, adapter_name)) = pollster::block_on(headless_device()) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        println!("adapter: {adapter_name}, {w}x{h}");

        let format = wgpu::TextureFormat::Bgra8Unorm;
        let (pipeline, bgl) = WgpuState::make_pipeline(&device, SHADER, format);
        let (frame_tex, frame_view) = WgpuState::make_frame_texture(&device, w, h);
        let sampler = WgpuState::make_sampler(&device);
        let uniform_buf = WgpuState::make_uniform_buf(&device);
        let (_mask_tex, mask_view) = WgpuState::make_mask_texture(&device, 1, 1);
        let layer_view = WgpuState::make_no_layer(&device);
        let bind_group = WgpuState::make_bind_group(
            &device, &bgl, &frame_view, &sampler, &uniform_buf, &mask_view, &layer_view,
        );

        let target = device.create_texture(&wgpu::TextureDescriptor {
            label:           Some("bench-target"),
            size:            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count:    1,
            dimension:       wgpu::TextureDimension::D2,
            format,
            usage:           wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats:    &[],
        });
        let target_view = target.create_view(&Default::default());

        let modes = [
            ("Bilinear", 0u32, 0.0, 0),
            ("Bicubic", 1, 0.0, 0),
            ("Sharp", 2, 0.0, 0),
            ("CleanEdge", 3, 0.0, 0),
            ("Bicubic sharpened", 1, 1.0, 0),
            ("Bicubic no fringes", 1, 0.0, 1),
            ("Bicubic both", 1, 1.0, 1),
            ("CleanEdge no fringes", 3, 0.0, 1),
        ];
        let edge_threshold = cv_core::AppState::default().edge_threshold;

        println!("{:<8} {:>5} {:>20} {:>10}", "frame", "zoom", "mode", "ms/frame");
        for (frame_name, pixels) in bench_frames(w, h) {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture:   &frame_tex,
                    mip_level: 0,
                    origin:    wgpu::Origin3d::ZERO,
                    aspect:    wgpu::TextureAspect::All,
                },
                &pixels,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: None },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
            for zoom in [10.0f32, 20.0] {
                let side = 1.0 / zoom;
                let crop = [0.5 - side / 2.0, 0.5 - side / 2.0, side, side];
                for (mode_name, mode, sharpen, defringe) in modes {
                    let uniforms = Uniforms {
                        crop,
                        color_mode: 0,
                        interp_mode: mode,
                        cursor_x: CURSOR_HIDDEN,
                        cursor_y: CURSOR_HIDDEN,
                        edge_threshold,
                        sharpen,
                        defringe,
                        text_layer: 0,
                        pointer: PointerDraw::marker(POINTER_NONE),
                        mark: MarkDraw::NONE,
                    };
                    queue.write_buffer(&uniform_buf, 0, &uniform_bytes(&uniforms));

                    // Warm up, then time.
                    for _ in 0..10 {
                        let mut enc = device.create_command_encoder(&Default::default());
                        encode_pass(&mut enc, &target_view, &pipeline, &bind_group);
                        queue.submit([enc.finish()]);
                    }
                    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");

                    let start = Instant::now();
                    for _ in 0..FRAMES {
                        let mut enc = device.create_command_encoder(&Default::default());
                        encode_pass(&mut enc, &target_view, &pipeline, &bind_group);
                        queue.submit([enc.finish()]);
                    }
                    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
                    let ms = start.elapsed().as_secs_f64() * 1000.0 / FRAMES as f64;
                    println!("{frame_name:<8} {zoom:>5} {mode_name:>20} {ms:>10.3}");
                }
            }
        }
    }

    /// Cost of uploading one 3840x2160 BGRA8 frame (roadmap 5.5a), the work `upload_frame` does
    /// for every new capture frame. Needs a GPU, so it is ignored by `cargo test`. Run with
    /// `cargo test --release -p cv-magnifier bench_upload_4k -- --ignored --nocapture`, with the
    /// GPU idle.
    ///
    /// Two numbers: the `write_texture` call alone (what the render thread waits for in a tick,
    /// the copy into wgpu's staging memory) and the whole upload to the point the GPU copy has
    /// finished (`submit` and wait).
    #[test]
    #[ignore]
    fn bench_upload_4k() {
        const W: u32 = 3840;
        const H: u32 = 2160;
        const FRAMES: u32 = 100;

        let Some((device, queue, adapter_name)) = pollster::block_on(headless_device()) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        println!("adapter: {adapter_name}");

        let (frame_tex, _view) = WgpuState::make_frame_texture(&device, W, H);
        let pixels = vec![0xEEu8; (W * H * 4) as usize];
        let upload = || {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture:   &frame_tex,
                    mip_level: 0,
                    origin:    wgpu::Origin3d::ZERO,
                    aspect:    wgpu::TextureAspect::All,
                },
                &pixels,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 4), rows_per_image: None },
                wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            );
        };

        // Warm up.
        for _ in 0..5 {
            upload();
            queue.submit([]);
        }
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");

        let mut call = std::time::Duration::ZERO;
        let mut call_max = std::time::Duration::ZERO;
        let start = Instant::now();
        for _ in 0..FRAMES {
            let t = Instant::now();
            upload();
            let d = t.elapsed();
            call += d;
            call_max = call_max.max(d);
            queue.submit([]);
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        }
        let total = start.elapsed();
        println!("{W}x{H} frame, {} MB", W * H * 4 / 1_000_000);
        println!(
            "write_texture call: avg {:.2} ms, max {:.2} ms",
            call.as_secs_f64() * 1000.0 / FRAMES as f64,
            call_max.as_secs_f64() * 1000.0,
        );
        println!(
            "upload to GPU copy finished: avg {:.2} ms",
            total.as_secs_f64() * 1000.0 / FRAMES as f64,
        );
    }

    /// The pointer shader (roadmap 6.2c2) on a tiny offscreen target: a 4x4 all-drawn mask with
    /// its hotspot at (1, 1), drawn at 2 output pixels per mask pixel with a 2 px outline, at
    /// output pixel (16, 16). Needs a GPU, so it is ignored by `cargo test`. Run with
    /// `cargo test -p cv-magnifier pointer_shader_draws_the_mask -- --ignored --nocapture`.
    ///
    /// The mask covers output pixels 14..22 on both axes; the outline adds two more on each side
    /// (12, 13 and 22, 23), and the disc leaves the corner (12, 12) out.
    #[test]
    #[ignore]
    fn pointer_shader_draws_the_mask() {
        let Some(target) = Offscreen::new([0, 0, 0]) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        let render = |uniforms: &Uniforms| target.render(uniforms);
        let rgb = Offscreen::rgb;

        let pointer = PointerDraw {
            kind: POINTER_SHAPE,
            mask: (4, 4),
            hotspot: (1, 1),
            size: 2.0,
            outline: 2.0,
            fill: [1.0, 0.0, 0.0, 1.0],
            outline_colour: [1.0, 1.0, 1.0, 1.0],
        };
        let uniforms = Uniforms {
            crop: [0.0, 0.0, 1.0, 1.0],
            color_mode: 0,
            interp_mode: 0,
            cursor_x: 16,
            cursor_y: 16,
            edge_threshold: 0.1,
            sharpen: 0.0,
            defringe: 0,
            text_layer: 0,
            pointer,
            mark: MarkDraw::NONE,
        };

        let out = render(&uniforms);
        let (red, white, black) = ([255, 0, 0], [255, 255, 255], [0, 0, 0]);
        assert_eq!(rgb(&out, 16, 16), red, "inside the mask");
        assert_eq!(rgb(&out, 14, 14), red, "mask corner, the first pixel left and above the hotspot");
        assert_eq!(rgb(&out, 21, 21), red, "mask corner, last pixel");
        assert_eq!(rgb(&out, 13, 16), white, "outline, left");
        assert_eq!(rgb(&out, 12, 16), white, "outline, two pixels out");
        assert_eq!(rgb(&out, 11, 16), black, "past the outline");
        assert_eq!(rgb(&out, 22, 16), white, "outline, right");
        assert_eq!(rgb(&out, 23, 16), white, "outline, two pixels out on the right");
        assert_eq!(rgb(&out, 24, 16), black, "past the outline, right");
        assert_eq!(rgb(&out, 13, 13), white, "outline, diagonal");
        assert_eq!(rgb(&out, 12, 12), black, "the disc leaves this corner out");
        assert_eq!(rgb(&out, 2, 2), black, "far from the pointer");

        let out = render(&Uniforms { cursor_x: CURSOR_HIDDEN, cursor_y: CURSOR_HIDDEN, ..uniforms });
        assert_eq!(rgb(&out, 16, 16), black, "out of view draws nothing");

        let out = render(&Uniforms { pointer: PointerDraw::marker(POINTER_NONE), ..uniforms });
        assert_eq!(rgb(&out, 16, 16), black, "kind none draws nothing");

        let circle = PointerDraw::marker(crate::magnifier::POINTER_CIRCLE);
        let out = render(&Uniforms { pointer: circle, ..uniforms });
        assert_eq!(rgb(&out, 16, 16), white, "the circle fallback");
        assert_eq!(rgb(&out, 16, 27), black, "the circle's ring");
    }

    /// A small offscreen target for the shader tests: a small frame and a 4x4 mask, all drawn.
    struct Offscreen {
        device: wgpu::Device,
        queue: wgpu::Queue,
        pipeline: wgpu::RenderPipeline,
        bind_group: wgpu::BindGroup,
        uniform_buf: wgpu::Buffer,
        sampler: wgpu::Sampler,
        /// As big as the target.
        text: TextLayer,
        target: wgpu::Texture,
        readback: wgpu::Buffer,
    }

    impl Offscreen {
        const SIDE: u32 = 32;
        /// SIDE * 4 bytes, padded to COPY_BYTES_PER_ROW_ALIGNMENT.
        const ROW: u32 = 256;

        /// A 4x4 frame of one colour. `None` when there is no DX12 adapter.
        fn new(frame_rgb: [u8; 3]) -> Option<Self> {
            Self::with_frame(4, 4, &[frame_rgb; 16])
        }

        /// A frame of `w * h` RGB pixels, top-down. `None` when there is no DX12 adapter.
        fn with_frame(w: u32, h: u32, frame_rgb: &[[u8; 3]]) -> Option<Self> {
            Self::with_shader(SHADER, w, h, frame_rgb)
        }

        fn with_shader(source: &str, w: u32, h: u32, frame_rgb: &[[u8; 3]]) -> Option<Self> {
            let (device, queue, adapter_name) = pollster::block_on(headless_device())?;
            println!("adapter: {adapter_name}");

            let format = wgpu::TextureFormat::Bgra8Unorm;
            let (pipeline, bgl) = WgpuState::make_pipeline(&device, source, format);
            let (frame_tex, frame_view) = WgpuState::make_frame_texture(&device, w, h);
            let sampler = WgpuState::make_sampler(&device);
            let uniform_buf = WgpuState::make_uniform_buf(&device);
            let (mask_tex, mask_view) = WgpuState::make_mask_texture(&device, 4, 4);
            let upload = |texture: &wgpu::Texture, bytes: &[u8]| {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level: 0,
                        origin:    wgpu::Origin3d::ZERO,
                        aspect:    wgpu::TextureAspect::All,
                    },
                    bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset:         0,
                        bytes_per_row:  Some(bytes.len() as u32 / texture.height()),
                        rows_per_image: None,
                    },
                    texture.size(),
                );
            };
            let bgra: Vec<u8> = frame_rgb.iter().flat_map(|&[r, g, b]| [b, g, r, 255]).collect();
            upload(&frame_tex, &bgra);
            upload(&mask_tex, &[255; 16]);
            let mut text = TextLayer::new(&device);
            let layer_view = text.resize(&device, (Self::SIDE, Self::SIDE)).expect("a new layer");
            let bind_group = WgpuState::make_bind_group(
                &device, &bgl, &frame_view, &sampler, &uniform_buf, &mask_view, &layer_view,
            );

            let target = device.create_texture(&wgpu::TextureDescriptor {
                label:           Some("offscreen-target"),
                size:            wgpu::Extent3d { width: Self::SIDE, height: Self::SIDE, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count:    1,
                dimension:       wgpu::TextureDimension::D2,
                format,
                usage:           wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats:    &[],
            });
            let readback = device.create_buffer(&wgpu::BufferDescriptor {
                label:              Some("offscreen-readback"),
                size:               (Self::ROW * Self::SIDE) as u64,
                usage:              wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            Some(Self { device, queue, pipeline, bind_group, uniform_buf, sampler, text, target, readback })
        }

        /// Draws all runs of `scene` into the text layer, for the renders after this. `view` is the
        /// part of the screen the target shows.
        fn draw_text(&mut self, scene: &TextScene, view: [f32; 4]) {
            self.text.upload(&self.device, &self.queue, &self.sampler, scene);
            let mut enc = self.device.create_command_encoder(&Default::default());
            let shown = vec![true; scene.runs.len()];
            self.text.encode(&self.queue, &mut enc, &LayerView { window: (Self::SIDE, Self::SIDE), view, shown });
            self.queue.submit([enc.finish()]);
        }

        /// Renders once and returns the target as BGRA rows of `ROW` bytes.
        fn render(&self, uniforms: &Uniforms) -> Vec<u8> {
            self.queue.write_buffer(&self.uniform_buf, 0, &uniform_bytes(uniforms));
            let mut enc = self.device.create_command_encoder(&Default::default());
            let view = self.target.create_view(&Default::default());
            encode_pass(&mut enc, &view, &self.pipeline, &self.bind_group);
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture:   &self.target,
                    mip_level: 0,
                    origin:    wgpu::Origin3d::ZERO,
                    aspect:    wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &self.readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset:         0,
                        bytes_per_row:  Some(Self::ROW),
                        rows_per_image: None,
                    },
                },
                wgpu::Extent3d { width: Self::SIDE, height: Self::SIDE, depth_or_array_layers: 1 },
            );
            self.queue.submit([enc.finish()]);
            self.readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
            self.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
            let bytes = self.readback.slice(..).get_mapped_range().expect("mapped range").to_vec();
            self.readback.unmap();
            bytes
        }

        fn rgb(bytes: &[u8], x: u32, y: u32) -> [u8; 3] {
            let at = (y * Self::ROW + x * 4) as usize;
            [bytes[at + 2], bytes[at + 1], bytes[at]]
        }
    }

    /// No pointer and no mark over the whole frame.
    fn plain() -> Uniforms {
        Uniforms {
            crop: [0.0, 0.0, 1.0, 1.0],
            color_mode: 0,
            interp_mode: 0,
            cursor_x: CURSOR_HIDDEN,
            cursor_y: CURSOR_HIDDEN,
            edge_threshold: 0.1,
            sharpen: 0.0,
            defringe: 0,
            text_layer: 0,
            pointer: PointerDraw::marker(POINTER_NONE),
            mark: MarkDraw::NONE,
        }
    }

    /// The mark (ADR 0030) on a word covering output pixels 10..20 by 12..18, with 3 px lines.
    /// Needs a GPU, so it is ignored by `cargo test`. Run with
    /// `cargo test -p cv-magnifier mark_ -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn mark_shader_draws_each_style() {
        let (grey, red) = ([100, 100, 100], [255, 0, 0]);
        let Some(target) = Offscreen::new(grey) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        let mark = |style: HighlightStyle, alpha| MarkDraw {
            rect: [10.0, 12.0, 20.0, 18.0],
            colour: [1.0, 0.0, 0.0, alpha],
            style: style.as_u32(),
            thickness: 3.0,
        };
        // Every pixel is either the mark's colour or the frame's.
        let check = |uniforms: &Uniforms, marked: [u8; 3], base: [u8; 3], hit: &dyn Fn(u32, u32) -> bool| {
            let out = target.render(uniforms);
            for y in 0..Offscreen::SIDE {
                for x in 0..Offscreen::SIDE {
                    let want = if hit(x, y) { marked } else { base };
                    let got = Offscreen::rgb(&out, x, y);
                    assert!(got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 1), "({x}, {y}): {got:?}, not {want:?}");
                }
            }
        };
        let word = |x: u32, y: u32| (10..20).contains(&x) && (12..18).contains(&y);
        let frame = |x: u32, y: u32| (7..23).contains(&x) && (9..21).contains(&y) && !word(x, y);
        let line = |x: u32, y: u32| (10..20).contains(&x) && (18..21).contains(&y);

        check(&Uniforms { mark: mark(HighlightStyle::Frame, 1.0), ..plain() }, red, grey, &frame);
        check(&Uniforms { mark: mark(HighlightStyle::Underline, 1.0), ..plain() }, red, grey, &line);
        // 35% red over grey 100: 100 + 0.35 * 155, and 65.
        check(&Uniforms { mark: mark(HighlightStyle::Block, 0.35), ..plain() }, [154, 65, 65], grey, &word);

        // The colour filters change the frame and leave the mark alone.
        for (color_mode, base) in [(1, [155; 3]), (2, [100; 3]), (3, [155; 3])] {
            let uniforms = Uniforms { color_mode, mark: mark(HighlightStyle::Frame, 1.0), ..plain() };
            check(&uniforms, red, base, &frame);
        }

        // The pointer is drawn over the mark: a blue 4x4 one with its corner at (8, 10).
        let pointer = PointerDraw {
            kind: POINTER_SHAPE,
            mask: (4, 4),
            hotspot: (0, 0),
            size: 1.0,
            outline: 0.0,
            fill: [0.0, 0.0, 1.0, 1.0],
            outline_colour: [0.0; 4],
        };
        let out = target.render(&Uniforms {
            cursor_x: 8,
            cursor_y: 10,
            pointer,
            mark: mark(HighlightStyle::Frame, 1.0),
            ..plain()
        });
        assert_eq!(Offscreen::rgb(&out, 9, 11), [0, 0, 255], "pointer over the frame's corner");
        assert_eq!(Offscreen::rgb(&out, 7, 9), red, "the frame beside it");
    }

    /// Style 0 draws nothing, whatever else the mark's fields hold (ADR 0030). Ignored and run as
    /// `mark_shader_draws_each_style`.
    #[test]
    #[ignore]
    fn mark_style_zero_changes_no_pixel() {
        let Some(target) = Offscreen::new([100, 150, 200]) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        let off = MarkDraw { rect: [10.0, 12.0, 20.0, 18.0], colour: [1.0; 4], style: 0, thickness: 3.0 };
        for color_mode in 0..4 {
            let without = target.render(&Uniforms { color_mode, ..plain() });
            assert_eq!(without, target.render(&Uniforms { color_mode, mark: off, ..plain() }));
        }
    }

    /// With no sharpening (ADR 0058) Bilinear and Bicubic draw what they drew before it: the same
    /// sums done here, on a frame of noise at 8x, where the positions are exact for the sampler.
    /// Needs a GPU, so it is ignored by `cargo test`. Run with
    /// `cargo test -p cv-magnifier sharpen -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn sharpen_strength_zero_matches_plain_sampling() {
        const SIDE: usize = 8;
        let (_, noise) = bench_frames(SIDE as u32, SIDE as u32).remove(2);
        let frame: Vec<[u8; 3]> = noise.chunks(4).map(|p| [p[2], p[1], p[0]]).collect();
        let Some(target) = Offscreen::with_frame(SIDE as u32, SIDE as u32, &frame) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        let bilinear = |t: f32| [0.0, 1.0 - t, t, 0.0];
        // Catmull-Rom, as `cubic_weights`.
        let bicubic = |t: f32| {
            let (t2, t3) = (t * t, t * t * t);
            [
                -0.5 * t3 + t2 - 0.5 * t,
                1.5 * t3 - 2.5 * t2 + 1.0,
                -1.5 * t3 + 2.0 * t2 + 0.5 * t,
                0.5 * t3 - 0.5 * t2,
            ]
        };
        // Texels 0..4 of 8 over 32 output pixels, so the clamped border is in it too.
        let crop = [0.0, 0.0, 0.5, 0.5];
        let check = |interp_mode, weights: &dyn Fn(f32) -> [f32; 4]| {
            let out = target.render(&Uniforms { crop, interp_mode, ..plain() });
            for y in 0..Offscreen::SIDE {
                for x in 0..Offscreen::SIDE {
                    let (px, py) = ((x as f32 + 0.5) / 8.0 - 0.5, (y as f32 + 0.5) / 8.0 - 0.5);
                    let (wx, wy) = (weights(px - px.floor()), weights(py - py.floor()));
                    let at = |p: f32, n: usize| (p.floor() as i32 + n as i32 - 1).clamp(0, SIDE as i32 - 1) as usize;
                    let got = Offscreen::rgb(&out, x, y);
                    for (c, got) in got.into_iter().enumerate() {
                        let sum: f32 = (0..4)
                            .flat_map(|j| (0..4).map(move |i| (i, j)))
                            .map(|(i, j)| wx[i] * wy[j] * frame[at(py, j) * SIDE + at(px, i)][c] as f32)
                            .sum();
                        let want = sum.clamp(0.0, 255.0);
                        assert!((got as f32 - want).abs() <= 1.0, "mode {interp_mode} ({x}, {y}) channel {c}: {got}, not {want}");
                    }
                }
            }
        };
        check(0, &bilinear);
        check(1, &bicubic);
    }

    /// Sharpening has nothing to sharpen in one colour. Ignored and run as
    /// `sharpen_strength_zero_matches_plain_sampling`.
    #[test]
    #[ignore]
    fn sharpening_leaves_a_flat_frame_alone() {
        let Some(target) = Offscreen::new([100, 150, 200]) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        for interp_mode in [0, 1] {
            let without = target.render(&Uniforms { interp_mode, ..plain() });
            assert_eq!(without, target.render(&Uniforms { interp_mode, sharpen: 1.0, ..plain() }));
        }
    }

    /// Black, one mid grey and white columns at 10x: the edge goes from 14 or more output pixels
    /// wide to at most 4 (ADR 0058). The view is placed so the grey column's centre falls between
    /// two output pixels; elsewhere Bilinear can take 5. Ignored and run as
    /// `sharpen_strength_zero_matches_plain_sampling`.
    #[test]
    #[ignore]
    fn sharpening_narrows_a_grey_edge() {
        let row = [0u8, 0, 0, 128, 255, 255, 255, 255].map(|v| [v; 3]);
        let Some(target) = Offscreen::with_frame(8, 8, &row.repeat(8)) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        // 3.2 texels over 32 output pixels, around the grey column's centre at 3.5.
        let crop = [1.9 / 8.0, 2.4 / 8.0, 3.2 / 8.0, 3.2 / 8.0];
        for interp_mode in [0, 1] {
            let width = |sharpen| {
                let out = target.render(&Uniforms { crop, interp_mode, sharpen, ..plain() });
                let v: Vec<u8> = (0..Offscreen::SIDE).map(|x| Offscreen::rgb(&out, x, 16)[0]).collect();
                assert!(v[0] < 26 && v[31] > 229, "{v:?}");
                assert!(v.windows(2).all(|p| p[0] <= p[1]), "never back down: {v:?}");
                v.iter().filter(|&&v| (26..=229).contains(&v)).count()
            };
            let (plain, sharp) = (width(0.0), width(1.0));
            println!("mode {interp_mode}: {plain} px, sharpened {sharp} px");
            assert!(plain >= 14);
            assert!(sharp <= 4);
        }
    }

    /// With fringe removal off (ADR 0059) Sharp draws each texel flat at 8x, where no output pixel
    /// sits in the blended strip. Bilinear and Bicubic with it off are in
    /// `sharpen_strength_zero_matches_plain_sampling`. Needs a GPU, so it is ignored by
    /// `cargo test`. Run with `cargo test -p cv-magnifier fringe -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn fringes_off_matches_plain_sampling() {
        const SIDE: usize = 8;
        let (_, noise) = bench_frames(SIDE as u32, SIDE as u32).remove(2);
        let frame: Vec<[u8; 3]> = noise.chunks(4).map(|p| [p[2], p[1], p[0]]).collect();
        let Some(target) = Offscreen::with_frame(SIDE as u32, SIDE as u32, &frame) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        let out = target.render(&Uniforms { crop: [0.0, 0.0, 0.5, 0.5], interp_mode: 2, ..plain() });
        for y in 0..Offscreen::SIDE {
            for x in 0..Offscreen::SIDE {
                let want = frame[y as usize / 8 * SIDE + x as usize / 8];
                let got = Offscreen::rgb(&out, x, y);
                assert!(got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 1), "({x}, {y}): {got:?}, not {want:?}");
            }
        }
    }

    /// One colour has no fringe, so it stays, grey or not. Ignored and run as
    /// `fringes_off_matches_plain_sampling`.
    #[test]
    #[ignore]
    fn fringe_removal_leaves_a_flat_frame_alone() {
        for colour in [[128, 128, 128], [20, 40, 220]] {
            let Some(target) = Offscreen::new(colour) else {
                println!("no DX12 adapter; skipped");
                return;
            };
            for interp_mode in 0..4 {
                let out = target.render(&Uniforms { interp_mode, defringe: 1, ..plain() });
                for y in 0..Offscreen::SIDE {
                    for x in 0..Offscreen::SIDE {
                        let got = Offscreen::rgb(&out, x, y);
                        assert!(got.iter().zip(colour).all(|(g, w)| g.abs_diff(w) <= 1), "mode {interp_mode} ({x}, {y}): {got:?}");
                    }
                }
            }
        }
    }

    /// Grey text has no colour to average, so every mode draws what it draws with fringe removal
    /// off. This also holds the blend done by hand in Bilinear and Sharp against the hardware
    /// sampler, which rounds its weights to 1/256, up to 1 step on each axis. Ignored and run as
    /// `fringes_off_matches_plain_sampling`.
    #[test]
    #[ignore]
    fn fringe_removal_leaves_grey_noise_alone() {
        let (_, noise) = bench_frames(8, 8).remove(2);
        let frame: Vec<[u8; 3]> = noise.chunks(4).map(|p| [p[0]; 3]).collect();
        let Some(target) = Offscreen::with_frame(8, 8, &frame) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        // About 10x inside the frame, and the whole frame with its clamped border.
        for crop in [[0.23, 0.31, 0.4, 0.4], [0.0, 0.0, 1.0, 1.0]] {
            for interp_mode in 0..4 {
                let render = |defringe| target.render(&Uniforms { crop, interp_mode, defringe, ..plain() });
                let (off, on) = (render(0), render(1));
                let worst = off.iter().zip(&on).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                println!("mode {interp_mode}: at most {worst} apart");
                assert!(worst <= 2);
            }
        }
    }

    /// A purple column between white ones, as ClearType leaves a thin stem: its colour drops to a
    /// third and its brightness stays (ADR 0059). Sharp at 10x, read at the column's centre.
    /// Ignored and run as `fringes_off_matches_plain_sampling`.
    #[test]
    #[ignore]
    fn fringe_removal_dulls_a_purple_column() {
        let mut row = [[255u8; 3]; 8];
        row[3] = [120, 0, 120];
        let Some(target) = Offscreen::with_frame(8, 8, &row.repeat(8)) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        // 3.2 texels over 32 output pixels, with the column's centre (3.5) in the middle.
        let crop = [1.9 / 8.0, 1.9 / 8.0, 3.2 / 8.0, 3.2 / 8.0];
        let read = |defringe| {
            let out = target.render(&Uniforms { crop, interp_mode: 2, defringe, ..plain() });
            let [r, g, b] = Offscreen::rgb(&out, 16, 16).map(f32::from);
            let spread = r.max(g).max(b) - r.min(g).min(b);
            (spread, 0.299 * r + 0.587 * g + 0.114 * b)
        };
        let ((spread_off, luma_off), (spread_on, luma_on)) = (read(0), read(1));
        println!("spread {spread_off} to {spread_on}, luma {luma_off} to {luma_on}");
        assert!((spread_off - 120.0).abs() <= 2.0);
        assert!((spread_on - 40.0).abs() <= 2.0);
        assert!((luma_on - luma_off).abs() <= 2.0);
    }

    /// A fixed scene at 10x: one run at (2, 2), 2x1 screen pixels, green on yellow, with one solid
    /// glyph 4 output pixels wide and high, 0.5 to the right and 0.2 down.
    fn small_scene() -> TextScene {
        let rect = ScreenRect { left: 2, top: 2, width: 2, height: 1 };
        TextScene {
            id: 1,
            epoch: 1,
            output: 0,
            scale: 10.0,
            runs: vec![PlacedRun {
                rect,
                background: [240, 240, 0],
                colour: [0, 120, 0],
                glyphs: vec![PlacedGlyph { mask: 0, x: 0.5, y: 0.2 }],
                underline: None,
            }],
            masks: vec![Arc::new(GlyphMask { width: 4, height: 4, data: vec![255; 16] })],
            frame: Arc::new(Frame { width: 8, height: 8, data: vec![0; 256], output: 0 }),
        }
    }

    /// 3.2 of 8 pixels from (1, 1), so 10x in the target, for `small_scene`.
    const SMALL_CROP: [f32; 4] = [1.0 / 8.0, 1.0 / 8.0, 3.2 / 8.0, 3.2 / 8.0];
    const SMALL_VIEW: [f32; 4] = [1.0, 1.0, 3.2, 3.2];

    /// While there is no scene (`text_layer` 0) every pixel is what it was before the shader had a
    /// text layer (ADR 0062): the same shader without those lines, in all modes and colour filters,
    /// sharpened and without fringes, under a mark and a pointer. The layer is full of text all the
    /// while. Needs a GPU, so it is ignored by `cargo test`. Run with
    /// `cargo test -p cv-magnifier text_layer -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn text_layer_zero_changes_no_pixel() {
        // The shader that never reads the layer.
        let read = "        text = textureLoad(layer_tex, vec2<i32>(in.pos.xy), 0);\n";
        assert_eq!(SHADER.matches(read).count(), 1);
        let before = SHADER.replace(read, "");
        assert!(!before.contains("textureLoad(layer_tex"));

        let (_, noise) = bench_frames(8, 8).remove(2);
        let frame: Vec<[u8; 3]> = noise.chunks(4).map(|p| [p[2], p[1], p[0]]).collect();
        let target = |source| Offscreen::with_shader(source, 8, 8, &frame);
        let (Some(before), Some(mut now)) = (target(&before), target(SHADER)) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        now.draw_text(&small_scene(), SMALL_VIEW);
        let mark = MarkDraw { rect: [4.0, 5.0, 12.0, 9.0], colour: [1.0, 0.0, 0.0, 0.35], style: 3, thickness: 0.0 };
        let pointer = PointerDraw {
            kind: POINTER_SHAPE,
            mask: (4, 4),
            hotspot: (0, 0),
            size: 1.5,
            outline: 2.0,
            fill: [0.0, 0.0, 1.0, 1.0],
            outline_colour: [1.0; 4],
        };
        let mut renders = 0;
        for crop in [SMALL_CROP, [0.23, 0.31, 0.4, 0.4], [0.0, 0.0, 1.0, 1.0]] {
            for interp_mode in 0..4 {
                for color_mode in 0..4 {
                    for (sharpen, defringe) in [(0.0, 0), (1.0, 0), (0.0, 1), (0.6, 1)] {
                        let uniforms = Uniforms {
                            crop,
                            interp_mode,
                            color_mode,
                            sharpen,
                            defringe,
                            cursor_x: 20,
                            cursor_y: 18,
                            pointer,
                            mark,
                            ..plain()
                        };
                        assert!(
                            before.render(&uniforms) == now.render(&uniforms),
                            "crop {crop:?} mode {interp_mode} filter {color_mode} sharpen {sharpen} defringe {defringe}"
                        );
                        renders += 1;
                    }
                }
            }
        }
        println!("{renders} renders the same");
    }

    /// Leaving the filter out where text covers the picture changes no pixel: with a scene, every mode,
    /// colour filter, sharpening and fringe setting gives what the same shader gives when it filters
    /// every pixel. Ignored and run as `text_layer_zero_changes_no_pixel`.
    #[test]
    #[ignore]
    fn text_layer_skipping_the_filter_changes_no_pixel() {
        assert_eq!(SHADER.matches("text.a < 1.0").count(), 1);
        let whole = SHADER.replace("text.a < 1.0", "true");

        let (_, noise) = bench_frames(8, 8).remove(2);
        let frame: Vec<[u8; 3]> = noise.chunks(4).map(|p| [p[2], p[1], p[0]]).collect();
        let target = |source| Offscreen::with_shader(source, 8, 8, &frame);
        let (Some(mut whole), Some(mut now)) = (target(&whole), target(SHADER)) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        let mut renders = 0;
        for left in [1.0, 1.37] {
            let crop = [left / 8.0, 1.0 / 8.0, 3.2 / 8.0, 3.2 / 8.0];
            for target in [&mut whole, &mut now] {
                target.draw_text(&small_scene(), [left, 1.0, 3.2, 3.2]);
            }
            for interp_mode in 0..4 {
                for color_mode in 0..4 {
                    for (sharpen, defringe) in [(0.0, 0), (1.0, 0), (0.0, 1), (0.6, 1)] {
                        let uniforms =
                            Uniforms { crop, interp_mode, color_mode, sharpen, defringe, text_layer: 1, ..plain() };
                        let out = now.render(&uniforms);
                        assert!(
                            whole.render(&uniforms) == out,
                            "left {left} mode {interp_mode} filter {color_mode} sharpen {sharpen} defringe {defringe}"
                        );
                        // Text is there, and so is the picture.
                        assert!(out != now.render(&Uniforms { text_layer: 0, ..uniforms }));
                        renders += 1;
                    }
                }
            }
        }
        println!("{renders} renders the same");
    }

    /// The run's background and its glyph are on the pixels they belong on at 10x, in every mode; the
    /// colour filters work on them; the picture is left alone around them. Ignored and run as
    /// `text_layer_zero_changes_no_pixel`.
    #[test]
    #[ignore]
    fn text_layer_draws_a_glyph_on_the_right_pixels() {
        let grey = [200; 3];
        let Some(mut target) = Offscreen::with_frame(8, 8, &[grey; 64]) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        target.draw_text(&small_scene(), SMALL_VIEW);
        let luma = |[r, g, b]: [u8; 3]| [(0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)).round() as u8; 3];
        let filters: [&dyn Fn([u8; 3]) -> [u8; 3]; 4] =
            [&|c| c, &|c| c.map(|v| 255 - v), &luma, &|c| luma(c).map(|v| 255 - v)];
        for interp_mode in 0..4 {
            for (color_mode, filter) in filters.iter().enumerate() {
                let uniforms =
                    Uniforms { crop: SMALL_CROP, interp_mode, color_mode: color_mode as u32, text_layer: 1, ..plain() };
                let out = target.render(&uniforms);
                for y in 0..Offscreen::SIDE {
                    for x in 0..Offscreen::SIDE {
                        // The run is at 10..30 by 10..20, the glyph 5 and 2 further in.
                        let base = if (15..19).contains(&x) && (12..16).contains(&y) {
                            [0, 120, 0]
                        } else if (10..30).contains(&x) && (10..20).contains(&y) {
                            [240, 240, 0]
                        } else {
                            grey
                        };
                        let (got, want) = (Offscreen::rgb(&out, x, y), filter(base));
                        assert!(
                            got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 1),
                            "mode {interp_mode} filter {color_mode} ({x}, {y}): {got:?}, not {want:?}"
                        );
                    }
                }
            }
        }
    }

    /// The mark and the pointer lie over redrawn text. Ignored and run as
    /// `text_layer_zero_changes_no_pixel`.
    #[test]
    #[ignore]
    fn text_layer_lies_under_the_mark_and_the_pointer() {
        let Some(mut target) = Offscreen::with_frame(8, 8, &[[200; 3]; 64]) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        target.draw_text(&small_scene(), SMALL_VIEW);
        let out = target.render(&Uniforms {
            crop: SMALL_CROP,
            text_layer: 1,
            // Inverted leaves both alone.
            color_mode: 1,
            cursor_x: 14,
            cursor_y: 11,
            pointer: PointerDraw {
                kind: POINTER_SHAPE,
                mask: (4, 4),
                hotspot: (0, 0),
                size: 1.0,
                outline: 0.0,
                fill: [0.0, 0.0, 1.0, 1.0],
                outline_colour: [0.0; 4],
            },
            mark: MarkDraw { rect: [10.0, 10.0, 30.0, 14.0], colour: [1.0, 0.0, 0.0, 1.0], style: 3, thickness: 0.0 },
            ..plain()
        });
        assert_eq!(Offscreen::rgb(&out, 16, 13), [0, 0, 255], "the pointer over the mark and a glyph");
        assert_eq!(Offscreen::rgb(&out, 18, 13), [255, 0, 0], "the mark over a glyph");
        assert_eq!(Offscreen::rgb(&out, 18, 15), [255, 135, 255], "the glyph, inverted");
        assert_eq!(Offscreen::rgb(&out, 25, 18), [15, 15, 255], "the background, inverted");
    }

    /// A page of text in a view of a monitor of `w` by `h` at `zoom`: 100 runs side by side in rows 20 pixels high,
    /// a glyph 11 pixels high every 8 pixels, 60 different ones. They cover most of the view, or, when
    /// `sparse`, are 40 pixels wide each and spread over it.
    fn bench_scene((w, h): (u32, u32), zoom: u32, sparse: bool) -> (TextScene, [f32; 4]) {
        let (width, height) = (w / zoom, h / zoom);
        let rows = height / 20;
        let (across, pitch) = if sparse { (10, height / 10) } else { (100_u32.div_ceil(rows), 20) };
        let run_width = if sparse { 40 } else { width / across };
        let (mask_width, mask_height) = (7 * zoom, 11 * zoom);
        let masks = (0..60u32).map(|n| {
            // Two stems and a bar, somewhere else in each.
            let covered = |i: u32| {
                let (x, y) = (i % mask_width / zoom, i / mask_width / zoom);
                x == n % 3 || x == 4 + n % 2 || y == n % 11
            };
            let data = (0..mask_width * mask_height).map(|i| if covered(i) { 255 } else { 0 }).collect();
            Arc::new(GlyphMask { width: mask_width, height: mask_height, data })
        });
        let runs = (0..100u32).map(|i| PlacedRun {
            rect: ScreenRect {
                left: (i % across * (width / across)) as i32,
                top: (i / across * pitch) as i32,
                width: run_width,
                height: 20,
            },
            background: [255; 3],
            colour: [20; 3],
            glyphs: (0..run_width / 8)
                .map(|n| PlacedGlyph { mask: ((i + n) % 60) as usize, x: (n * 8) as f32 + 0.3, y: 5.0 })
                .collect(),
            underline: None,
        });
        let frame = Arc::new(Frame { width: w, height: h, data: vec![255; (w * h * 4) as usize], output: 0 });
        let scene = TextScene {
            id: 1,
            epoch: 1,
            output: 0,
            scale: zoom as f32,
            runs: runs.collect(),
            masks: masks.collect(),
            frame,
        };
        (scene, [0.0, 0.0, width as f32, height as f32])
    }

    /// What 100 runs cost at 3840x2160, or at `CV_BENCH_SIZE` (over 3 ms in all at 2560x1440 is too
    /// much, ADR 0062 and 0069). Needs a GPU, so it is
    /// ignored by `cargo test`. Run with
    /// `cargo test --release -p cv-magnifier bench_text_4k -- --ignored --nocapture`, with the GPU idle.
    ///
    /// Per frame, as `bench_modes_4k` measures: the magnify pass alone, with the layer laid over it
    /// (nothing moves), and with the layer drawn again too (the view moves). Then what the render
    /// thread does once for a new scene, and for every new captured frame.
    #[test]
    #[ignore]
    fn bench_text_4k() {
        let (w, h) = bench_size();
        const FRAMES: u32 = 300;

        let Some((device, queue, adapter_name)) = pollster::block_on(headless_device()) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        println!("adapter: {adapter_name}, {w}x{h}");
        let wait = || device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");

        let format = wgpu::TextureFormat::Bgra8Unorm;
        let (pipeline, bgl) = WgpuState::make_pipeline(&device, SHADER, format);
        let (frame_tex, frame_view) = WgpuState::make_frame_texture(&device, w, h);
        // Diagonal stripes, the slowest picture of `bench_modes_4k`.
        let (_, stripes) = bench_frames(w, h).remove(1);
        queue.write_texture(
            frame_tex.as_image_copy(),
            &stripes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: None },
            frame_tex.size(),
        );
        let sampler = WgpuState::make_sampler(&device);
        let uniform_buf = WgpuState::make_uniform_buf(&device);
        let (_mask_tex, mask_view) = WgpuState::make_mask_texture(&device, 1, 1);
        let start = Instant::now();
        let mut text = TextLayer::new(&device);
        println!("text layer pipeline: {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
        let layer_view = text.resize(&device, (w, h)).expect("a new layer");
        let bind_group = WgpuState::make_bind_group(
            &device, &bgl, &frame_view, &sampler, &uniform_buf, &mask_view, &layer_view,
        );
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label:           Some("bench-target"),
            size:            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count:    1,
            dimension:       wgpu::TextureDimension::D2,
            format,
            usage:           wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats:    &[],
        });
        let target_view = target.create_view(&Default::default());

        for (zoom, sparse) in [(10, false), (2, false), (2, true)] {
            let (scene, view) = bench_scene((w, h), zoom, sparse);
            let glyphs: usize = scene.runs.iter().map(|r| r.glyphs.len()).sum();
            let covered: u32 = scene.runs.iter().map(|r| r.rect.width * r.rect.height).sum();
            println!(
                "{zoom}x: {} runs over {:.1}% of the view, {glyphs} glyphs, {} masks",
                scene.runs.len(),
                100.0 * covered as f32 / (view[2] * view[3]),
                scene.masks.len()
            );
            let start = Instant::now();
            text.upload(&device, &queue, &sampler, &scene);
            let call = start.elapsed();
            queue.submit([]);
            wait();
            println!(
                "  a new scene: {:.2} ms for the render thread, {:.2} ms until it is on the GPU",
                call.as_secs_f64() * 1000.0,
                start.elapsed().as_secs_f64() * 1000.0
            );
            let output = OutputInfo { idx: 0, left: 0, top: 0, width: w, height: h };
            let again = Frame { data: scene.frame.data.clone(), ..*scene.frame };
            let start = Instant::now();
            for _ in 0..20 {
                assert!(scene.runs.iter().all(|r| same_pixels(&scene.frame, &again, &output, &r.rect)));
            }
            println!("  comparing the runs with a new frame: {:.2} ms", start.elapsed().as_secs_f64() * 1000.0 / 20.0);

            let layer = LayerView { window: (w, h), view, shown: vec![true; scene.runs.len()] };
            let edge_threshold = cv_core::AppState::default().edge_threshold;
            let modes = [
                ("Bilinear", 0, 0.0, 0),
                ("Bicubic", 1, 0.0, 0),
                ("Sharp", 2, 0.0, 0),
                ("CleanEdge", 3, 0.0, 0),
                ("Bicubic sharpened", 1, 1.0, 0),
                ("Bicubic no fringes", 1, 0.0, 1),
                ("Bicubic both", 1, 1.0, 1),
                ("CleanEdge no fringes", 3, 0.0, 1),
            ];
            for (name, interp_mode, sharpen, defringe) in modes {
                let ms = [(0, false), (1, false), (1, true)].map(|(text_layer, moving)| {
                    let crop = [0.0, 0.0, view[2] / w as f32, view[3] / h as f32];
                    let uniforms = Uniforms { crop, interp_mode, sharpen, defringe, edge_threshold, text_layer, ..plain() };
                    queue.write_buffer(&uniform_buf, 0, &uniform_bytes(&uniforms));
                    let frame = || {
                        if moving {
                            let mut enc = device.create_command_encoder(&Default::default());
                            text.encode(&queue, &mut enc, &layer);
                            queue.submit([enc.finish()]);
                        }
                        let mut enc = device.create_command_encoder(&Default::default());
                        encode_pass(&mut enc, &target_view, &pipeline, &bind_group);
                        queue.submit([enc.finish()]);
                    };
                    // The layer once, for the frames that only lay it over.
                    let mut enc = device.create_command_encoder(&Default::default());
                    text.encode(&queue, &mut enc, &layer);
                    queue.submit([enc.finish()]);
                    (0..10).for_each(|_| frame());
                    wait();
                    let start = Instant::now();
                    (0..FRAMES).for_each(|_| frame());
                    wait();
                    start.elapsed().as_secs_f64() * 1000.0 / FRAMES as f64
                });
                println!("  {name:>20}: {:.3} ms, with text {:.3}, with text moving {:.3}", ms[0], ms[1], ms[2]);
            }
        }
    }

    /// How long the magnify pipeline takes to compile, which every start of the app waits for (ADR
    /// 0059 nearly added 3 s). Needs a GPU, so it is ignored by `cargo test`. Run with
    /// `cargo test --release -p cv-magnifier bench_pipeline -- --ignored --nocapture`, more than once:
    /// within one run a second pipeline takes a few ms.
    #[test]
    #[ignore]
    fn bench_pipeline() {
        let Some((device, _queue, adapter_name)) = pollster::block_on(headless_device()) else {
            println!("no DX12 adapter; skipped");
            return;
        };
        println!("adapter: {adapter_name}");
        let start = Instant::now();
        WgpuState::make_pipeline(&device, SHADER, wgpu::TextureFormat::Bgra8Unorm);
        println!("magnify pipeline: {:.0} ms", start.elapsed().as_secs_f64() * 1000.0);
    }

    async fn headless_device() -> Option<(wgpu::Device, wgpu::Queue, String)> {
        let instance = dx12_instance();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference:       wgpu::PowerPreference::HighPerformance,
                compatible_surface:     None,
                force_fallback_adapter: false,
                apply_limit_buckets:    false,
            })
            .await
            .ok()?;
        let name = adapter.get_info().name;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .ok()?;
        Some((device, queue, name))
    }

    /// BGRA8 test frames: flat grey, hard diagonal black/white stripes, and noise.
    fn bench_frames(w: u32, h: u32) -> Vec<(&'static str, Vec<u8>)> {
        let n = (w * h) as usize;
        let flat = vec![0xEEu8; n * 4];

        let mut stripes = Vec::with_capacity(n * 4);
        for y in 0..h {
            for x in 0..w {
                let v = if ((x + y) / 3) % 2 == 0 { 0x00 } else { 0xFF };
                stripes.extend_from_slice(&[v, v, v, 0xFF]);
            }
        }

        let mut noise = Vec::with_capacity(n * 4);
        let mut s: u32 = 0x1234_5678;
        for _ in 0..n {
            // xorshift32
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let [b, g, r, _] = s.to_le_bytes();
            noise.extend_from_slice(&[b, g, r, 0xFF]);
        }

        vec![("flat", flat), ("stripes", stripes), ("noise", noise)]
    }
}
