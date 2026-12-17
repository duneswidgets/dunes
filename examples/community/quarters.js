function draw(w) {
  const now = w.hour * 4 + w.minute / 15;
  const left = 24 * 60 - w.hour * 60 - w.minute;
  const ops = [
    ["text", Math.floor(left / 60) + "h " + (left % 60) + "m", 66, 27, 19, "#ffffff"],
    ["text", "left", 136, 28, 13, "#aebcff"]
  ];
  for (let i = 0; i < 96; i++) {
    const x = 24 + (i % 12) * 12, y = 56 + Math.floor(i / 12) * 14.5;
    const on = i < Math.floor(now), here = i === Math.floor(now);
    ops.push(["dot", x, y, here ? 5 : 3.6, here ? "#ffb454" : on ? "#7fa2ff" : "#33458f"]);
  }
  return ops;
}