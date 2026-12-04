# Generic Terrain Project

An exercise in a basic terrain generation and chunking program. To use, simply call `cargo run` and it will open a window displaying the generated terrain.

The generator chunks terrain and generates with a level of detail, so the chunks closest to the camera will be of highest quality while those far away will be much lower quality. Generation is ran in a separate thread so the rendering itself remains smooth.

The project uses [GLFW](https://glfw.org/) for window management and OpenGl for hardware-accelerated rendering.

The RNG seed is taken from the system clock, so the generated terrain will be different each time you run the program (although there's not too much to see beyond the first run :/).

## Controls

- WASD to move the camera left/right and forwards/backwards
- Space to rise, shift to lower
- C to zoom in

## License

This project is licensed under the [GPLv3 license](https://www.gnu.org/licenses/gpl-3.0.en.html) under the additional condition that no materials may be used for the training of an AI system. See LICENSE or [https://alex-seltzer.com/LICENSE](https://alex-seltzer.com/LICENSE) for the full license.