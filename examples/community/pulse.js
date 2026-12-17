function draw(w) {
  const ops = [
    ["text", "CPU LOAD", 90, 33, 12, "#86f6c4"],
    ["text", Math.round(w.cpu) + "%", 90, 70, 36, "#ffffff"]
  ];
  for (let i = 0; i < 23; i++) {
    const y = Math.sin(w.t * 4 + i * 0.46);
    const h = 3 + (1 + y) * (4 + w.cpu / 6);
    ops.push(["line", 24+i*6, 118-h, 24+i*6, 118+h, 3, w.taps % 2 ? "#ffb660" : "#70efb5"]);
  }
  return ops;
}