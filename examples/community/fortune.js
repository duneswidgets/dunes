function draw(w) {
  const says = ["Yes", "No", "Ask later", "Surely", "Not today", "Go for it", "Sleep on it", "Of course", "Hmm, no"];
  if (!w.taps) return [["text", "Ask, then tap", 90, 92, 16, "#ffd9cf"]];
  const pick = says[(w.taps * 7 + w.taps * w.taps) % says.length];
  return [["text", pick, 90, 92, pick.length > 8 ? 20 : 25, "#ffffff"]];
}