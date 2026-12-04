use noise::{HybridMulti, NoiseFn, OpenSimplex, Worley};

// --------------- TRAIT + STRUCT DEFS -------------------

// Represents the raw mesh data generated, is passed to the renderer to be initialized into an OpenGL mesh
#[derive(Debug)]
pub struct MeshRawData {
    pub points: Vec<f32>,
    pub indices: Vec<u32>,
    pub lod: u32
}

// Represents a color. Mainly for implementing operations for convenience
struct Color {
    pub color: [f64; 3],
}
impl std::ops::Add for Color {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Color { color: [self.color[0] + rhs.color[0], self.color[1] + rhs.color[1], self.color[2] + rhs.color[2]] }
    }
}
impl std::ops::AddAssign for Color {
    fn add_assign(&mut self, rhs: Self) {
        *self = Color { color: [self.color[0] + rhs.color[0], self.color[1] + rhs.color[1], self.color[2] + rhs.color[2]] };
    }
}
impl std::ops::Mul<f64> for Color {
    type Output = Self;
    fn mul(self, rhs: f64) -> Self {
        Color { color: [
            self.color[0] * rhs,
            self.color[1] * rhs,
            self.color[2] * rhs,
        ] }
    }
}

// Represents both the height of a point and its color
struct ColorHeight {
    pub height: f64,
    pub color: Color,
}

// Generatable structs can be used to generate terrain at a given point
trait Generatable {
    fn generate(&self, position: &[f64; 2]) -> ColorHeight;
}

// This generator produces rolling, uneven hills
struct HillsGenerator {
    noice_func: HybridMulti<OpenSimplex>,
}
impl HillsGenerator {
    // Convenience function to initialize an instance of the object
    pub fn init(noise_seed: u32) -> HillsGenerator {
        HillsGenerator { noice_func: HybridMulti::<OpenSimplex>::new(noise_seed) }
    }
}
impl Generatable for HillsGenerator {
    // Uses five octaves of noise 
    fn generate(&self, position: &[f64; 2]) -> ColorHeight {
        let mut to_return = self.noice_func.get(*position);

        to_return += self.noice_func.get([position[0] * 2., position[1] * 2.]) * 0.25;
        to_return += self.noice_func.get([position[0] * 4., position[1] * 4.]) * 0.125;
        to_return += self.noice_func.get([position[0] * 8., position[1] * 8.]) * 0.0625;
        // to_return += self.noice_func.get([position[0] * 16., position[1] * 16.]) * 0.0625;

        // let color_mod: f64 = self.noice_func.get([position[0] * 3., position[1] * 3.]);

        ColorHeight {
            height: to_return,
            color: Color { color: [0., 1., 0.] }
            // color: Color { color: [0., 0.8 + 0.2 * color_mod, 0.] }
        }
    }
}

// A different form of terrain gen, not anything in particular, to use in biome switching. Turned out similar to sand dunes I guess
struct OtherGenerator {
    noice_func: noise::Value,
}
impl OtherGenerator {
    // Convenience function to initialize an instance of the object
    pub fn init(noise_seed: u32) -> OtherGenerator {
        OtherGenerator { noice_func: noise::Value::new(noise_seed) }
    }
}
impl Generatable for OtherGenerator {
    // Uses five octaves of noise 
    fn generate(&self, position: &[f64; 2]) -> ColorHeight {
        let other_arg = [position[0], position[1]];
        // let other_arg = [(position[0]*16.).floor()/16., (position[1]*16.).floor()/16.];

        let mut to_return = self.noice_func.get(other_arg);

        to_return += self.noice_func.get([other_arg[0] * 8., other_arg[1] * 8.]) * 0.625;
        to_return += self.noice_func.get([other_arg[0] * 16., other_arg[1] * 16.]) * 0.3;

        ColorHeight {
            height: to_return * 0.1,
            color: Color { color: [0.85, 0.85, 0.75] }
        }
    }
}

// --------------- GENERATION LOGIC -------------------

// const MASTER_NOISE_SCALING: f64 = 0.3;
const MASTER_NOISE_SCALING: f64 = 0.02;
const BIOME_NOISE_SCALING: f64 = 0.3;
const WATER_HEIGHT_LEVEL: f64 = -0.2;

fn calculate_normal(points: [[f32; 3]; 3]) -> [f32; 3] {
    let vec_ab = [
        points[1][0] - points[0][0],
        points[1][1] - points[0][1],
        points[1][2] - points[0][2],
    ];
    let vec_ac = [
        points[2][0] - points[0][0],
        points[2][1] - points[0][1],
        points[2][2] - points[0][2],
    ];
    vecmath::vec3_normalized(vecmath::vec3_cross(vec_ab, vec_ac))
}

pub fn generate_test_mesh() -> MeshRawData {
    MeshRawData {
        points: vec![
            0., 0.5, 0.5,    1., 1., 0.,   0., 0., 1.,
            0., -0.5, -0.5,  1., 1., 0.,   0., 0., 1.,
            0., 0.5, -0.5,   1., 1., 0.,   0., 0., 1.,
            0., -0.5, 0.5,   1., 1., 0.,   0., 0., 1.,
        ],
        indices: vec![0, 1, 2, 0, 1, 3],
        lod: 0
    }
}

pub fn generate_mesh(noise_seed: u32, chunk_pos: [i32; 2], chunk_size: f32, lod: u32) -> MeshRawData {
    let height_noise_object: HybridMulti<OpenSimplex> = HybridMulti::<OpenSimplex>::new(noise_seed);
    // let noise_object: OpenSimplex = OpenSimplex::new(noise_seed);
    let _color_noise_object: Worley = Worley::new(noise_seed);

    let hills_gen: HillsGenerator = HillsGenerator::init(noise_seed);
    let other_gen: OtherGenerator = OtherGenerator::init(noise_seed);

    let chunk_offset: [f64; 2] = [chunk_pos[0] as f64 * chunk_size as f64, chunk_pos[1] as f64 * chunk_size as f64];

    let size_measure: usize = 2_usize.pow(lod) + 1;
    let inv_size_measure: f32 = chunk_size / (2_f32.powf(lod as f32));

    let noise_scaling: f64 = MASTER_NOISE_SCALING * 4. / chunk_size as f64;

    let mut raw_points: Vec<Vec<f32>> = Vec::new();
    let mut mesh_point_data: Vec<f32> = Vec::new();

    for x in 0..size_measure {
        raw_points.push(Vec::new());
        for y in 0..size_measure {
            let normal_arg: [f64; 2] = [((x as f64) * (inv_size_measure as f64) + chunk_offset[0]) * noise_scaling, ((y as f64) * (inv_size_measure as f64) + chunk_offset[1]) * noise_scaling];

            let biome_float = height_noise_object.get([normal_arg[0] * BIOME_NOISE_SCALING, normal_arg[1] * BIOME_NOISE_SCALING]).abs() as f32;
            // let amount_hills = 1.;
            let amount_hills = ((biome_float * 3.)-0.5).clamp(0., 1.) as f64;

            let mut construct_height = 0.;
            let mut constuct_color: Color = Color { color: [0., 0., 0.] };

            let zoomed_out_arg = [normal_arg[0] * 0.03, normal_arg[1] * 0.03];
            let zoomed_out_height = height_noise_object.get(zoomed_out_arg) * 5.;
            construct_height += zoomed_out_height;

            let hills_output = hills_gen.generate(&normal_arg);

            construct_height += hills_output.height * amount_hills;
            constuct_color += hills_output.color * amount_hills;

            let other_terrain_val = other_gen.generate(&normal_arg);

            construct_height += other_terrain_val.height * (1.-amount_hills);
            constuct_color += other_terrain_val.color * (1.-amount_hills);

            construct_height *= 5.;

            if construct_height < WATER_HEIGHT_LEVEL {
                construct_height = WATER_HEIGHT_LEVEL;
            }

            if construct_height == WATER_HEIGHT_LEVEL {
                constuct_color = Color { color: [0., 0., 0.] };
            }
            
            raw_points.get_mut(x).unwrap().push(construct_height as f32);

            let temp_points: [f32; 3] = [(x as f32) * inv_size_measure, raw_points[x][y] * 0.2 * chunk_size, (y as f32) * inv_size_measure];

            mesh_point_data.push(temp_points[0]);
            mesh_point_data.push(temp_points[1]);
            mesh_point_data.push(temp_points[2]);

            mesh_point_data.push(constuct_color.color[0] as f32);
            mesh_point_data.push(constuct_color.color[1] as f32);
            mesh_point_data.push(constuct_color.color[2] as f32);
            // mesh_point_data.push(if construct_height == WATER_HEIGHT_LEVEL { 1. } else { 0. });

            // Temp holder normal data. To be overwritten after index creation.
            mesh_point_data.push(1.);
            mesh_point_data.push(0.);
            mesh_point_data.push(0.);
        }
    }

    let mut mesh_index_data: Vec<u32> = Vec::new();

    for x in 0..size_measure-1 {
        for y in 0..size_measure-1 {
            let initial_corner: u32 = (x + y*size_measure) as u32;
            mesh_index_data.push(initial_corner);
            mesh_index_data.push(initial_corner+1);
            mesh_index_data.push(initial_corner+(size_measure as u32)+1);

            mesh_index_data.push(initial_corner);
            mesh_index_data.push(initial_corner+(size_measure as u32));
            mesh_index_data.push(initial_corner+(size_measure as u32)+1);
        }
    }

    let mut actual_to_return: Vec<f32> = Vec::new();
    for ind in mesh_index_data.iter() {
        for i in 0..9 {
            actual_to_return.push(*mesh_point_data.get(((ind*9)+i) as usize).unwrap());
        }
    }

    for i in 0..mesh_index_data.len()/3 {
        let point_1: [f32; 3] = [
            *actual_to_return.get((i*3)*9).unwrap(),
            *actual_to_return.get((i*3)*9+1).unwrap(),
            *actual_to_return.get((i*3)*9+2).unwrap(),
        ];
        let point_2: [f32; 3] = [
            *actual_to_return.get((i*3+1)*9).unwrap(),
            *actual_to_return.get((i*3+1)*9+1).unwrap(),
            *actual_to_return.get((i*3+1)*9+2).unwrap(),
        ];
        let point_3: [f32; 3] = [
            *actual_to_return.get((i*3+2)*9).unwrap(),
            *actual_to_return.get((i*3+2)*9+1).unwrap(),
            *actual_to_return.get((i*3+2)*9+2).unwrap(),
        ];
        let calcd_normal: [f32; 3] = calculate_normal([point_1, point_2, point_3]);
        
        for p in 0..3 {
            for ii in 0..3 {
                *actual_to_return.get_mut((i*3+p)*9+6+ii).unwrap() = calcd_normal[ii];
            }
        }
    }
    
    MeshRawData {
        points: actual_to_return,
        indices: mesh_index_data,
        lod
        // indices: vec![0, 1, 3, 0, 2, 3]
    }
}