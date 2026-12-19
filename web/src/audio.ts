// The speaker is sampled by the board at 48 kHz, even when the browser
// renders at a different frame rate. Keep a short scheduling cushion.
export class SpeakerOutput {
  private context?: AudioContext
  private gain?: GainNode
  private next = 0
  private playing = new Set<AudioBufferSourceNode>()

  async open() {
    if (!this.context) {
      this.context = new AudioContext()
      this.gain = this.context.createGain()
      this.gain.gain.value = 0.35
      this.gain.connect(this.context.destination)
    }
    await this.context.resume()
  }

  push(samples: Float32Array, speed: number) {
    const ctx = this.context
    if (!ctx || ctx.state !== 'running' || !samples.length || !this.gain) return
    if (this.next > ctx.currentTime + 0.2) this.flush()
    const buffer = ctx.createBuffer(1, samples.length, 48000)
    buffer.getChannelData(0).set(samples)
    const source = ctx.createBufferSource()
    source.buffer = buffer
    source.playbackRate.value = speed
    source.connect(this.gain)
    if (this.next < ctx.currentTime + 0.003) this.next = ctx.currentTime + 0.045
    this.playing.add(source)
    source.onended = () => this.playing.delete(source)
    source.start(this.next)
    this.next += buffer.duration / speed
  }

  flush() {
    this.next = 0
    for (const node of this.playing) node.stop()
    this.playing.clear()
  }

  dispose() {
    this.flush()
    void this.context?.close()
  }
}
