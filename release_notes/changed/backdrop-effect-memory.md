gpui_renderer_wgpu, gpui_renderer_metal: Use less memory for backdrop effects.
Their offscreen steps read the frame without a copy of it, and wgpu reuses
textures that later steps no longer need.
