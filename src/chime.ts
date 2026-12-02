export async function playChime() {
  const audio = new AudioContext()
  for (const [index, frequency] of [523.25, 659.25, 783.99].entries()) {
    const start = audio.currentTime + index * .09
    const oscillator = audio.createOscillator()
    const gain = audio.createGain()
    oscillator.frequency.value = frequency
    gain.gain.setValueAtTime(.0001, start)
    gain.gain.exponentialRampToValueAtTime(.075, start + .025)
    gain.gain.exponentialRampToValueAtTime(.0001, start + .29)
    oscillator.connect(gain).connect(audio.destination)
    oscillator.start(start)
    oscillator.stop(start + .3)
    if (index === 2) oscillator.onended = () => { void audio.close() }
  }
  if (audio.state === 'suspended') {
    try {
      await audio.resume()
    } catch (error) {
      await audio.close()
      throw error
    }
  }
}
