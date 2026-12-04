#version 330
out vec4 out_color;

in vec3 v_color;
in vec3 out_normal;
in vec3 cam_direction;
in float height;

void main() {
    out_color = vec4(v_color, 1.0);
    // out_color = vec4(out_normal, 1.0);
    // out_color.xyz *= (max(height, -10.)/16.)+0.8;
    
    out_color *= abs(dot(out_normal, vec3(0., 0., 1.)))*0.5 + 0.5;

    if(height <= 0.) {
        out_color.xyz = vec3(0.1, 0.1, 1.);
    }
    // out_color *= abs(dot(out_normal, cam_direction*vec3(1., 0., 1.)))*0.5 + 0.5;
    // out_color *= abs(dot(out_normal, cam_direction))*0.5 + 0.5;
}