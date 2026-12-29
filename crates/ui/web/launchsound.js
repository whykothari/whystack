const CHORD = [98, 146.8, 196.4, 246.9, 293];

function startPad(audio) {
  const volume = audio.createGain();
  const filter = audio.createBiquadFilter();
  filter.type = "lowpass";
  filter.frequency.value = 620;
  volume.gain.value = 0;
  volume.gain.linearRampToValueAtTime(0.09, audio.currentTime + 2.5);
  const voices = CHORD.flatMap((pitch, i) => {
    const tone = audio.createOscillator();
    const level = audio.createGain();
    const sway = audio.createOscillator();
    const swayLevel = audio.createGain();
    tone.type = i % 2 ? "triangle" : "sawtooth";
    tone.frequency.value = pitch;
    level.gain.value = 0.22;
    sway.frequency.value = 0.05 + i * 0.023;
    swayLevel.gain.value = 0.16;
    sway.connect(swayLevel).connect(level.gain);
    tone.connect(level).connect(filter);
    tone.start();
    sway.start();
    return [tone, sway];
  });
  filter.connect(volume).connect(audio.destination);
  return () => {
    volume.gain.cancelScheduledValues(audio.currentTime);
    volume.gain.setTargetAtTime(0, audio.currentTime, 0.2);
    for (const voice of voices) voice.stop(audio.currentTime + 1.2);
  };
}

const WAKE = ["click", "keydown", "touchend"];
const KEY = "whystack-sound";

export function soundButton(button) {
  if (!window.AudioContext) return;
  let audio;
  let stop = null;
  let waiting = true;
  function set(on) {
    audio ??= new AudioContext();
    audio.resume();
    stop?.();
    stop = on ? startPad(audio) : null;
    button.setAttribute("aria-pressed", String(on));
    button.textContent = on ? "Sound on" : "Sound off";
  }
  function settle() {
    waiting = false;
    for (const name of WAKE) removeEventListener(name, wake);
  }
  async function wake(event) {
    if (button.contains(event.target)) return settle();
    audio ??= new AudioContext();
    await audio.resume();
    if (!waiting) return;
    settle();
    set(true);
  }
  button.hidden = false;
  button.addEventListener("click", () => {
    set(!stop);
    localStorage.setItem(KEY, stop ? "on" : "off");
  });
  document.addEventListener("visibilitychange", () => (document.hidden ? audio?.suspend() : audio?.resume()));
  if (localStorage.getItem(KEY) === "off") button.textContent = "Sound off";
  else for (const name of WAKE) addEventListener(name, wake);
}
