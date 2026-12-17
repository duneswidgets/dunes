function draw(w) {
  const ops = [];
  const near = w.taps % 2;
  for (let i = 0; i < 14; i++) {
    const a = w.t * (0.16 + (i % 5) * 0.05) + i * 2.4;
    let x = 90 + Math.cos(a) * (28 + (i * 37) % 52);
    let y = 112 + Math.sin(a * 1.3 + i) * (14 + (i * 23) % 40);
    if (near) {
      x = w.x + (x - 90) * 0.28;
      y = w.y + (y - 112) * 0.28;
    }
    const glow = 0.5 + 0.5 * Math.sin(w.t * 2 + i * 1.7);
    ops.push(["dot", x, y, 2.4 + glow * 1.6, glow > 0.5 ? "#b98a2c" : "#6d5524"]);
    ops.push(["dot", x, y, 1 + glow * 0.9, "#fff0a8"]);
  }
  return ops;
}