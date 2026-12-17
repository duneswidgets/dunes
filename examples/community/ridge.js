function draw(w) {
  const pad = n => String(n).padStart(2, "0");
  const half = w.taps % 2;
  const h = half ? (w.hour % 12 || 12) : w.hour;
  const ops = [["text", (half ? h : pad(h)) + ":" + pad(w.minute), 90, 50, 46, "#fff6ea"]];
  if (half) ops.push(["text", w.hour < 12 ? "AM" : "PM", 90, 82, 12, "#ffe1c8"]);
  return ops;
}