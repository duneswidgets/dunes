// Dunes: Meteor shower
// Tap above the horizon to move the comet. Tap below to change the wind.
if clicked {
    if y < 125 {
        put(0, x);
        put(1, y);
    } else {
        put(2, (read(2) + 1.0) % 3.0);
    }
}
fade("#111938", "#624484");
let wind = read(2);
for i in 0..36 {
    let j = i.to_float();
    let u = (19.0 + j * 41.5 + (21.0 + wind * 26.0) * t) % 215.0 - 15.0;
    let v = (j * 27.3 + t * (22.0 + (j % 5.0) * 6.0)) % 163.0;
    line(u, v, u - wind * 2.0 - 1.0, v - 3.0, 1.0, "#89EBEEFF");
}
let cx = if read(0) == 0.0 { 109.0 } else { read(0) };
let cy = if read(1) == 0.0 { 66.0 } else { read(1) };
let comet = cx + sin(t * 1.8) * 11.0;
line(comet - 40, cy - 33, comet, cy, 8, "#38FFCBAB");
line(comet - 22, cy - 18, comet, cy, 5, "#99FFE1C0");
dot(comet, cy, 9, accent);
dot(comet, cy, 5, "#FFFFFF");
dot(36, 211, 100, "#241D45");
dot(175, 205, 99, "#151E38");
label("Wind  " + (1 + wind.to_int()) + " / 3", 90, 145, 15, "#FFFFFF");
label("Tap here to change", 90, 163, 11, "#B7C6EB");
