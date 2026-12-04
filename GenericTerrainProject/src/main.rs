// GPLv3 with additional conditions, see https://alex-seltzer.com/LICENSE

// Snippets taken from https://github.com/rust-windowing/gl-rs/blob/master/gl/examples/triangle.rs for shader compilation
// These snippets available under the Apache v2.0 License, which can be found at http://www.apache.org/licenses/

extern crate gl;
extern crate glfw;
extern crate gl_loader;

use glfw::{Action, Context, Key::self};
use gl::{types::*};
use std::{collections::HashMap, f32::consts::PI, ffi::CString, sync::mpsc, thread};

pub mod terrain_gen;

const CHUNK_WORLD_SIZE: f32 = 16.; // Size of each chunk in world space
const RENDER_DISTANCE: i32 = 3; // Not the true render distance per se, but more so a measure of how the chunk quality decreases with distance
const MAX_CHUNKS_PER_FRAME: u32 = 1200; // Based on my system (Lie!) I found that world gen is limited by the mesh generation, and not the loading to OpenGL, so this was maxed out

const CAMERA_SPEED: f32 = 0.3; // Distance per frame
const CAMERA_TURN_SPEED: f32 = 0.002; // Radians per piexel of mouse movement

const LOD: u32 = 6; // Only the LOD for the nearest RENDER_DISTANCE chunks, then beyond that it decreases

// Represents an action on one chunk, either adds a new chunk, updates a new one with a new LOD, or outright deletes it
enum ThreadToMainMessage {
    Delete([i32; 2]),
    Add([i32; 2], terrain_gen::MeshRawData),
    Update([i32; 2], terrain_gen::MeshRawData),
}

// Holds the current buttons held for purposes of camera movement
// WASD are used to move the camera in the plane, space and shift go up and down
struct ButtonsHeld {
    w: bool,
    a: bool,
    s: bool,
    d: bool,
    space: bool,
    shift: bool,
    c: bool,
}

// Represents a facing direction in 3d space using the theta-phi orientation you learned in 259
// The y and z coordinates are swapped with each other from what you're used to... for some reason...
#[derive(Debug)]
struct ThetaPhi {
    theta: f32,
    phi: f32,
}
impl ThetaPhi {
    pub fn to_glm_vec3(&self) -> glm::Vector3<f32> {
        glm::Vector3 { x: self.theta.cos()*self.phi.sin(), z: self.theta.sin()*self.phi.sin(), y: self.phi.cos() }
    }
    pub fn to_glm_vec3_flat(&self) -> glm::Vector3<f32> {
        glm::Vector3 { x: self.theta.cos(), z: self.theta.sin(), y: 0. }
    }
}

// Represents one chunk's mesh to be rendered each frame. ==
#[derive(Debug)]
struct MeshData {
    pub vao: u32,
    pub _vbo: u32,
    pub _ebo: u32,
    pub num_tris: u32,
    pub _lod: u32,
    pub _raw_data: terrain_gen::MeshRawData
}
impl MeshData {
    // Binds the OpenGl mesh
    pub fn bind_mesh(&self) {
        unsafe { gl::BindVertexArray(self.vao) };
    }

    // Draws the OpenGl mesh, automatically binding it first
    pub fn draw_mesh(&self) {
        unsafe {
            self.bind_mesh();
            gl::DrawArrays(gl::TRIANGLES, 0, (self.num_tris*3) as i32);
        }
    }

    // Unloads the OpenGL buffer containing the mesh data
    pub fn unload(&self) {
        unsafe {
            gl::DeleteBuffers(1, &self.vao);
        }
    }
}

// Converts raw mesh data, in the form of vectors of floats, into an OpenGl mesh object stroed as the MeshData type
fn construct_mesh_from_raw(raw_mesh: terrain_gen::MeshRawData) -> MeshData {
    let mut vao = 0;
    let mut vbo = 0;
    let mut ebo = 0;

    // OpenGl bullshit
    unsafe {
        gl::GenVertexArrays(1, &mut vao);
        gl::BindVertexArray(vao);

        gl::GenBuffers(1, &mut vbo);
        gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
        gl::BufferData(gl::ARRAY_BUFFER, (size_of::<f32>() * raw_mesh.points.len()) as GLsizeiptr, raw_mesh.points.as_ptr().cast(), gl::STATIC_DRAW);

        gl::GenBuffers(1, &mut ebo);
        gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, ebo);
        gl::BufferData(gl::ELEMENT_ARRAY_BUFFER, (size_of::<u32>() * raw_mesh.indices.len()) as isize, raw_mesh.indices.as_ptr().cast(), gl::STATIC_DRAW);

        gl::VertexAttribPointer(0, 3, gl::FLOAT, gl::FALSE as GLboolean, 9 * size_of::<GLfloat>() as i32,
            std::ptr::null::<GLvoid>());
        gl::EnableVertexAttribArray(0);

        gl::VertexAttribPointer(1, 3, gl::FLOAT, gl::FALSE as GLboolean, 9 * size_of::<GLfloat>() as i32,
            (3 * size_of::<GLfloat>()) as *const GLvoid);
        gl::EnableVertexAttribArray(1);

        gl::VertexAttribPointer(2, 3, gl::FLOAT, gl::FALSE as GLboolean, 9 * size_of::<GLfloat>() as i32,
            (6 * size_of::<GLfloat>()) as *const GLvoid);
        gl::EnableVertexAttribArray(2);
    }
    
    MeshData {
        vao,
        _vbo: vbo,
        _ebo: ebo,
        _lod: raw_mesh.lod,
        num_tris: (raw_mesh.points.len() / 3) as u32,
        _raw_data: raw_mesh
    }
}

// These two functions taken from the source linked at the start of the file
fn compile_shader(src: &str, ty: GLenum) -> GLuint {
    let shader;
    unsafe {
        shader = gl::CreateShader(ty);
        // Attempt to compile the shader
        let c_str = CString::new(src.as_bytes()).unwrap();
        gl::ShaderSource(shader, 1, &c_str.as_ptr(), std::ptr::null());
        gl::CompileShader(shader);

        // Get the compile status
        let mut status = gl::FALSE as GLint;
        gl::GetShaderiv(shader, gl::COMPILE_STATUS, &mut status);

        // Fail on error
        if status != (gl::TRUE as GLint) {
            let mut len = 0;
            let mut outlen = 0;
            gl::GetShaderiv(shader, gl::INFO_LOG_LENGTH, &mut len);
            let mut buf = Vec::with_capacity(len as usize);
            gl::GetShaderInfoLog(
                shader,
                len,
                &mut outlen, // Number of characters written excluding null terminator
                buf.as_mut_ptr() as *mut GLchar,
            );
            buf.set_len(outlen as usize);
            panic!(
                "{}",
                str::from_utf8(&buf).expect("ShaderInfoLog not valid utf8")
            );
        }
    }
    shader
}

fn link_program(vs: GLuint, fs: GLuint) -> GLuint {
    unsafe {
        let program = gl::CreateProgram();
        gl::AttachShader(program, vs);
        gl::AttachShader(program, fs);
        gl::LinkProgram(program);
        // Get the link status
        let mut status = gl::FALSE as GLint;
        gl::GetProgramiv(program, gl::LINK_STATUS, &mut status);

        // Fail on error
        if status != (gl::TRUE as GLint) {
            let mut len = 0;
            let mut outlen = 0;
            gl::GetProgramiv(program, gl::INFO_LOG_LENGTH, &mut len);
            let mut buf = Vec::with_capacity(len as usize);
            gl::GetProgramInfoLog(
                program,
                len,
                &mut outlen, // Number of characters written excluding null terminator
                buf.as_mut_ptr() as *mut GLchar,
            );
            buf.set_len(outlen as usize);
            panic!(
                "{}",
                str::from_utf8(&buf).expect("ProgramInfoLog not valid utf8")
            );
        }
        program
    }
}

fn handle_movement(camera_position: &mut glm::Vector3<f32>, camera_direction: &ThetaPhi, current_buttons_held: &ButtonsHeld) {
    if current_buttons_held.w {
        *camera_position = *camera_position + (*camera_direction).to_glm_vec3_flat() * CAMERA_SPEED;
    }
    if current_buttons_held.s {
        *camera_position = *camera_position - (*camera_direction).to_glm_vec3_flat() * CAMERA_SPEED;
    }
    if current_buttons_held.d {
        *camera_position = *camera_position + glm::cross((*camera_direction).to_glm_vec3_flat(), glm::Vector3::new(0., 1., 0.)) * CAMERA_SPEED;
    }
    if current_buttons_held.a {
        *camera_position = *camera_position - glm::cross((*camera_direction).to_glm_vec3_flat(), glm::Vector3::new(0., 1., 0.)) * CAMERA_SPEED;
    }
    if current_buttons_held.space {
        camera_position.y += CAMERA_SPEED;
    }
    if current_buttons_held.shift {
        camera_position.y -= CAMERA_SPEED;
    }
}

// Returns the LOD of a chunk based on its distance. LOD starts out as the LOD variable at the camera, and decreases by one every RENDER_DISTANCE chunks away by taxicab distance.
// Cannot be negative, determining which chunks to show / hide
fn get_lod_by_distance(distance: i32) -> i32 {
    let tmp = std::cmp::max(-1, (LOD as i32) - (distance-2)/RENDER_DISTANCE);
    if tmp < -10 {
        -1
    } else if tmp < -5 {
        0
    } else if tmp < 0 {
        1
    } else {
        tmp.max(0)
    }
}

fn main() {
    let mut camera_position: glm::Vector3<f32> = glm::vec3(0., 5., 0.); // Holds current camera position
    let mut camera_direction: ThetaPhi = ThetaPhi { theta: 0., phi: 0.5*PI }; // Holds current camera rotation

    let mut last_mouse_pos: [f32; 2] = [0., 0.]; // Last mouse position, to use for finding mouse displacement for camera rotation

    let mut current_buttons_held: ButtonsHeld = ButtonsHeld { w: false, a: false, s: false, d: false, space: false, shift: false, c: false };

    let mut _last_chunk_occupied: [i32; 2] = [0, 0]; // Chunk occupied last frame, used to check if the chunk position changed, to initiate a rerender
    
    let mut current_chunks_loaded: HashMap<[i32; 2], MeshData> = HashMap::new(); // Master HashMap of all chunks being rendered

    let vs_src: String = std::fs::read_to_string("./data/shaders/vs.glsl").unwrap();
    let fs_src: String = std::fs::read_to_string("./data/shaders/fs.glsl").unwrap();

    // Initialize GLFW
    let mut glfw = glfw::init(glfw::fail_on_errors).unwrap();

    // Enable 4x MSAA anti-aliasing and maximize window by default
    glfw.window_hint(glfw::WindowHint::Samples(Some(4)));
    glfw.window_hint(glfw::WindowHint::Maximized(true));

    // Create window
    let (mut window, events) = glfw.create_window(1600, 800, "Generic Terrain Project", glfw::WindowMode::Windowed)
        .expect("Failed to create GLFW window.");

    window.set_key_polling(true);
    window.make_current();

    window.set_cursor_pos_polling(true);
    window.set_cursor_mode(glfw::CursorMode::Disabled);

    // Load OpenGl functions
    gl_loader::init_gl();

    gl::load_with(|symbol| gl_loader::get_proc_address(symbol) as *const _);

    // Enable V-Sync
    glfw.set_swap_interval(glfw::SwapInterval::Adaptive);

    // Initialize shaders
    let vertex_shader = compile_shader(&vs_src.into_boxed_str().to_owned(), gl::VERTEX_SHADER);
    let fragment_shader = compile_shader(&fs_src.into_boxed_str().to_owned(), gl::FRAGMENT_SHADER);
    let program = link_program(vertex_shader, fragment_shader);

    // Initialize message channels for sending data between the main and rendering threads
    let (thread_to_main_sender, thread_to_main_receiver) = mpsc::channel();
    let (main_to_thread_sender, main_to_thread_receiver) = mpsc::channel();

    // Randomize the world each run based on the system clock
    let rng_seed: u128 = std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH).unwrap().as_millis();

    // All the separate thread logic is stored here lol
    // OpenGl is single threaded, and chunk generation is Cpu intensive, so chunks are rendered in a separate thread and sent to the main thread to be loaded into OpenGl
    // The main thread sends whenever a new chunk has been entered, the rendering thread sends any chunk actions
    // This thread, while actually rendering, consistently uses 100% of one Cpu thread
    thread::spawn(move || {
        // Wait for the initial chunk positon to be sent over before beginning rendering
        let mut thread_last_position: [i32; 2] = main_to_thread_receiver.recv().unwrap(); // Copy of the main thread's last position

        // HashMap containing the LODs of all loaded chunks. Always up to date with the main thread's (or should be)
        let mut thread_current_chunks: HashMap<[i32; 2], u32> = HashMap::new();

        // Main rendering loop -- never ends
        'main_thread_loop: loop {
            // Check if any chunks are out of range and if so, delete them immediately
            // This is done first to prevent out-of-range chunks from sticking around
            thread_current_chunks.iter().for_each(|(index, _lod)| {
                let taxicab_distance = std::cmp::max((index[0] - thread_last_position[0]).abs(), (index[1] - thread_last_position[1]).abs());
                if get_lod_by_distance(taxicab_distance) < 0 {
                    thread_to_main_sender.send(
                        ThreadToMainMessage::Delete(*index)
                    ).unwrap();
                }
            });

            // Loop in concentric squares around the camera of increasing edge length
            for rr in 0..LOD*(RENDER_DISTANCE as u32 + 10)  {
                let r: i32 = rr as i32; // Why can't you cast i32 to u32 by default????

                // Loop over all squares in the square of edge length rr
                for x in thread_last_position[0]-(r+1)..thread_last_position[0]+(r+1) {
                    for y in thread_last_position[1]-(r+1)..thread_last_position[1]+(r+1) {
                        // If the chunk is not on the edge, skip it
                        let taxicab_distance = std::cmp::max((x - thread_last_position[0]).abs(), (y - thread_last_position[1]).abs());
                        if taxicab_distance != r { continue; }

                        let intended_lod: i32 = get_lod_by_distance(taxicab_distance);

                        // Check what LOD, if any, the chunk already has
                        match thread_current_chunks.get(&[x, y]) {
                            None => { // Needs to be loaded, so generate the chunk anew
                                if intended_lod < 0 { return; } // Don't generate if too far away

                                // Send to main thread
                                let _ = thread_to_main_sender.send(
                                    ThreadToMainMessage::Add(
                                        [x, y],
                                        terrain_gen::generate_mesh(rng_seed as u32, [x, y], CHUNK_WORLD_SIZE, intended_lod as u32)
                                    )
                                );

                                // Record in rendering thread
                                thread_current_chunks.insert([x, y], intended_lod as u32);
                            },
                            Some(chunk_lod) => { // Previously loaded
                                if intended_lod < 0 { // Should now be unloaded because it's out of distance
                                    thread_to_main_sender.send(
                                        ThreadToMainMessage::Delete([x, y])
                                    ).unwrap();
                                } else if intended_lod as u32 != *chunk_lod { // In distance but of a new LOD, so send an update
                                    let _ = thread_to_main_sender.send(
                                        ThreadToMainMessage::Update(
                                            [x, y],
                                            terrain_gen::generate_mesh(rng_seed as u32, [x, y], CHUNK_WORLD_SIZE, intended_lod as u32)
                                        )
                                    );
                                    thread_current_chunks.insert([x, y], intended_lod as u32);
                                }
                            }
                        }

                        // If a new LOD is received in the middle of rendering, start again from the new camera chunk position
                        if let Ok(index) = main_to_thread_receiver.try_recv() {
                            thread_last_position = index;
                            // println!("Thread received new chunk mid-check: {:?}", thread_last_position);
                            continue 'main_thread_loop;
                        }
                    }
                }
            }
            
            // Rendering has completed, wait until a new chunk position is received
            // This call is blocking
            thread_last_position = main_to_thread_receiver.recv().expect("Oops");
        }
    });

    main_to_thread_sender.send([0, 0]).expect("What the error"); // Send initial chunk position and start rendering

    // Enable depth test
    unsafe {
        gl::Enable(gl::DEPTH_TEST);
    }

    // Time of the last frame, previously used to calculate fps (now unused)
    let mut _last_time: f64 = glfw.get_time();

    // Current system time
    let mut _current_time = glfw.get_time() as f32;

    // Main loop
    // Runs at a smooth 60fps on my machine
    while !window.should_close() {
        // Poll window size
        let (wwidth, wheight) = window.get_framebuffer_size();

        // Optional line to print fps
        // println!("{}", 1./(glfw.get_time()-_current_time as f64));
        _current_time = glfw.get_time() as f32;

        unsafe { // Render prep: update opengl and transformation matrices
            // Clear color and depth buffers
            gl::Clear(gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);
            gl::Viewport(0, 0, wwidth, wheight);

            // Make shaders current
            gl::UseProgram(program);

            // Update time uniform, used for waves
            let position_index: i32 = gl::GetUniformLocation(program, CString::new("time").unwrap().as_ptr());
            gl::Uniform1f(position_index, _current_time);

            // Used for fixing stretching by window aspect ratio
            let x_stretch_index: i32 = gl::GetUniformLocation(program, CString::new("x_stretch").unwrap().as_ptr());
            gl::Uniform1f(x_stretch_index, (wwidth as f32) / (wheight as f32));

            // Calculate the perspective transform matrices and update the vertex shader's uniforms
            let perspective_matrix: glm::Matrix4<f32> = glm::ext::perspective(glm::radians(if current_buttons_held.c { 30. } else { 90. }), 1., 0.1, 4000.0);

            let perspective_atr: i32 = gl::GetUniformLocation(program, CString::new("perspective").unwrap().as_ptr());
            gl::UniformMatrix4fv(perspective_atr, 1, gl::FALSE, perspective_matrix.as_array().as_ptr().cast());

            let view_matrix: glm::Matrix4<f32> = glm::ext::look_at(
                camera_position,
                camera_position + camera_direction.to_glm_vec3(),
                glm::Vector3 { x: 0., y: 1., z: 0. }
            );

            let view_atr: i32 = gl::GetUniformLocation(program, CString::new("view").unwrap().as_ptr());
            gl::UniformMatrix4fv(view_atr, 1, gl::FALSE, view_matrix.as_array().as_ptr().cast());

            // transform_matrix held the rotation over time previous, but now is unneeded and so remains identity
            let identity_matrix: glm::Matrix4<f32> = glm::Matrix4::new(
                glm::Vector4::new(1., 0., 0., 0.),
                glm::Vector4::new(0., 1., 0., 0.),
                glm::Vector4::new(0., 0., 1., 0.),
                glm::Vector4::new(0., 0., 0., 1.)
            );
            let transform_matrix = glm::ext::rotate(&identity_matrix, 0., glm::Vector3::new(0., 0., 1.));

            let final_transform_atr: i32 = gl::GetUniformLocation(program, CString::new("final_transform").unwrap().as_ptr());
            gl::UniformMatrix4fv(final_transform_atr, 1, gl::FALSE, transform_matrix.as_array().as_ptr().cast());

            let camera_direction_atr: i32 = gl::GetUniformLocation(program, CString::new("camera_direction").unwrap().as_ptr());
            let camera_direction_array: glm::Vector3<f32> = camera_direction.to_glm_vec3();
            gl::Uniform3f(camera_direction_atr, camera_direction_array.x, camera_direction_array.y, camera_direction_array.z);

            // Do the actual rendering
            // Loop over every loaded chunk and call its render function
            for (index, mesh_to_render) in &current_chunks_loaded {
                let translate_matrix = glm::ext::translate(&identity_matrix, glm::Vector3::new(index[0] as f32 * CHUNK_WORLD_SIZE, 0., index[1] as f32 * CHUNK_WORLD_SIZE));
                gl::UniformMatrix4fv(final_transform_atr, 1, gl::FALSE, translate_matrix.as_array().as_ptr().cast());
                mesh_to_render.draw_mesh();
            }
        }

        // Get current chunk position, and if it's changed since the last frame, send a rerender message to the rendering thread
        let current_chunk_pos: [i32; 2] = [(camera_position.x / CHUNK_WORLD_SIZE).floor() as i32, (camera_position.z / CHUNK_WORLD_SIZE).floor() as i32];
        
        if _last_chunk_occupied != current_chunk_pos {
            main_to_thread_sender.send(current_chunk_pos).expect("What the error");
            _last_chunk_occupied = current_chunk_pos;
        }

        // Load up to MAX_CHUNKS_PER_FRAME per frame
        for mut _i in 0..MAX_CHUNKS_PER_FRAME {
            // Loop over all chunk action messages received from the rendering thread and apply them
            if let Ok(chunk_msg) = thread_to_main_receiver.try_recv() {
                match chunk_msg {
                    ThreadToMainMessage::Add(index, raw_mesh) => {
                        let mesh_obj = construct_mesh_from_raw(raw_mesh);
                        current_chunks_loaded.insert(index, mesh_obj);
                    },

                    ThreadToMainMessage::Delete(index) => {
                        if let Some(chunk) = current_chunks_loaded.remove(&index) {
                            chunk.unload();
                        }
                    },

                    ThreadToMainMessage::Update(index, raw_mesh) => {
                        if let Some(chunk) = current_chunks_loaded.remove(&index) {
                            chunk.unload();
                        }

                        let mesh_obj = construct_mesh_from_raw(raw_mesh);
                        current_chunks_loaded.insert(index, mesh_obj);
                    }
                }
            } else {
                // If no more chunk messages, kill the loop
                break;
            }
        }

        // GLFW window events
        window.swap_buffers();
        glfw.poll_events();

        // Handle all window events received in the last frame
        for (_, event) in glfw::flush_messages(&events) {
            handle_window_event(&mut window, event, &mut current_buttons_held, &mut camera_direction, &mut last_mouse_pos);
        }

        // Update camera movement
        handle_movement(&mut camera_position, &camera_direction, &current_buttons_held);
    }
}

fn handle_window_event(window: &mut glfw::Window, event: glfw::WindowEvent, current_buttons_held: &mut ButtonsHeld, camera_direction: &mut ThetaPhi, last_mouse_pos: &mut [f32; 2]) {
    if let glfw::WindowEvent::Key(Key::Escape, _, Action::Press, _) = event { // Close window if Esc is pressed
        window.set_should_close(true);
    }

    // Check if keys were pressed or released and update the current_buttons_held struct appropriately
    if let glfw::WindowEvent::Key(_key, _scancode, action, _modifiers) = event {
        if _key == glfw::Key::W  {
            current_buttons_held.w = action != Action::Release; // Must be != Release because when held, we also receive the repeat event, which we want to filter
        } else if _key == glfw::Key::A {
            current_buttons_held.a = action != Action::Release;
        } else if _key == glfw::Key::S {
            current_buttons_held.s = action != Action::Release;
        } else if _key == glfw::Key::D {
            current_buttons_held.d = action != Action::Release;
        } else if _key == glfw::Key::Space {
            current_buttons_held.space = action != Action::Release;
        } else if _key == glfw::Key::LeftShift {
            current_buttons_held.shift = action != Action::Release;
        } else if _key == glfw::Key::C {
            current_buttons_held.c = action != Action::Release;
        }
    }

    // Update camera facing angle based on mouse movement
    if let glfw::WindowEvent::CursorPos(xposs, yposs) = event {
        let xpos: f32 = xposs as f32;
        let ypos: f32 = yposs as f32;
        
        if last_mouse_pos[0] == 0. && last_mouse_pos[1] == 0. {
            *last_mouse_pos = [xpos, ypos];
        } else {
            let dx = last_mouse_pos[0] - xpos;
            let dy = last_mouse_pos[1] - ypos;

            camera_direction.theta -= dx * CAMERA_TURN_SPEED;
            camera_direction.phi -= dy * CAMERA_TURN_SPEED;

            camera_direction.phi = camera_direction.phi.clamp(0.01, PI-0.01);
            camera_direction.theta %= 2.*PI;

            *last_mouse_pos = [xpos, ypos];

            // println!("{:?}", camera_direction);
            // println!("{:?}", camera_direction.to_glm_vec3());
            // println!();
        }
    }
}