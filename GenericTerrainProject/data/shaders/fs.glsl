// GPLv3 with additional conditions, see https://alex-seltzer.com/LICENSE

#version 330
out vec4 out_color;

in vec3 v_color;
in vec3 out_normal;
in vec3 cam_direction;
in float height;

uniform float time;

void main() {
    out_color = vec4(v_color, 1.0);
    
    out_color *= abs(dot(out_normal, vec3(0., 0., 1.)))*0.5 + 0.5;

    if(height <= 0.) {
        out_color.xyz = vec3(0.1, 0.1, 1.);
        if(-abs(sin(time*1.5+height*5)) < -0.7+height) { // Apply waves
            out_color.xyz = vec3(0.7, 0.7, 1.);
        }
    }
}