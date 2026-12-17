// Dunes: Rally
// A two-player score keeper. The first side to reach 11 with a two-point lead wins.
let a = read(0);
let b = read(1);
if clicked {
    if y > 141.0 {
        put(0, 0);
        put(1, 0);
    } else if read(2) == 0.0 {
        if x < 90.0 { put(0, a + 1); } else { put(1, b + 1); }
    }
}
a = read(0);
b = read(1);
let win = (a >= 11 || b >= 11) && (a - b).abs() >= 2;
put(2, if win { 1 } else { 0 });
bg("#1D2030");
label(if win { "GAME!" } else { "RALLY" }, 90, 22, 13, "#FFFFFF");
rect(10, 42, 76, 90, 14, accent);
rect(94, 42, 76, 90, 14, "#FBB990");
label(a.to_int(), 48, 81, 32, "#131C28");
label(b.to_int(), 132, 81, 32, "#131C28");
label("LEFT", 48, 113, 11, "#131C28");
label("RIGHT", 132, 113, 11, "#131C28");
label("Reset scores", 90, 155, 13, "#CAD9EC");
