function draw(w) {
  const hand = (turn, length, width, color) => {
    const a = turn * Math.PI * 2;
    return ["line", 90, 90, 90 + Math.sin(a) * length, 90 - Math.cos(a) * length, width, color];
  };
  const s = w.t % 60;
  return [
    hand((w.hour % 12 + w.minute / 60) / 12, 36, 6, "#12335c"),
    hand((w.minute + s / 60) / 60, 54, 4, "#12335c"),
    hand(s / 60, 58, 1.8, "#ff6a3d"),
    ["dot", 90, 90, 5, "#ff6a3d"]
  ];
}