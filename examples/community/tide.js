function draw(w) {
  const ops = [];
  const level = 150 - w.cpu;
  for (let layer = 0; layer < 3; layer++) {
    for (let x = 0; x < 36; x++) {
      const wave = Math.sin(x * 0.28 + w.t * (1.1 + layer * 0.4) + layer * 2) * (4 - layer);
      const y = level + layer * 11 + wave;
      ops.push(["rect", x * 5, y, 5.6, 190 - y, 0, ["#4f7fb8", "#2f5f9e", "#1d4580"][layer]]);
    }
  }
  if (w.taps % 2 === 0) {
    ops.push(["text", Math.round(w.cpu) + "%", 90, 30, 30, "#ffffff"]);
    ops.push(["text", "processor", 90, 54, 12, "#ffe3dc"]);
  }
  return ops;
}