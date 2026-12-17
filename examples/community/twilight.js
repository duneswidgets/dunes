function draw(w) {
  const pad = n => String(n).padStart(2, "0");
  const h = w.taps % 2 ? (w.hour % 12 || 12) : w.hour;
  const time = pad(h) + ":" + pad(w.minute);
  return [
    ["text", time, 90, 80, 38, "#ffffff"],
    ["text", w.taps % 2 ? (w.hour < 12 ? "AM" : "PM") : "LOCAL TIME", 90, 108, 10, "#ffe1db"]
  ];
}