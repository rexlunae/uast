# Bitcode fixtures

`sdl-colors-ps.dxbc` is the Shader Model 6 pixel shader SDL compiles with `dxc` for its
Direct3D 12 renderer, taken from the byte array in SDL's
`src/render/direct3d12/D3D12_PixelShader_Colors.h`. `sdl-fullscreen-vert.metallib` is
the macOS Metal library of SDL's GPU blit vertex shader, from the `FullscreenVert`
array in `src/gpu/metal/Metal_Blit.h`. SDL is distributed under the zlib license,
Copyright (C) 1997-2026 Sam Lantinga.

Each `.dump` is `llvm-bcanalyzer-18 -dump` of the bitcode inside: for the container,
the bitcode its `DXIL` chunk places; for the library, the wrapped module its bitcode
region holds (`offset` and `size` at header bytes 0x48 and 0x50).
