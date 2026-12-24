gpui_renderer_d3d11: Draw backdrop effects on GPUs with Direct3D feature level
11.0. Their WGSL is translated to HLSL and compiled on other threads when an
effect first appears, or before that with the new
`Window::prepare_effect_shader`. Until then, and if a shader doesn't compile,
`Window::supports_backdrop_effects` is false, and the window is drawn again when
that changes.
