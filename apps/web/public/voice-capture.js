/* global AudioWorkletProcessor, sampleRate, registerProcessor */
/* Capture mono PCM in fixed 100 ms frames without retaining raw audio. */
class VoiceCapture extends AudioWorkletProcessor {
  constructor() {
    super();
    this.phase = 0;
    this.sum = 0;
    this.count = 0;
    this.frame = new Int16Array(1600);
    this.offset = 0;
  }
  process(inputs) {
    const channels = inputs[0];
    if (!channels?.length) return true;
    for (let i = 0; i < channels[0].length; i++) {
      let value = 0;
      for (const channel of channels) value += channel[i] / channels.length;
      this.sum += value;
      this.count++;
      this.phase += 16000;
      if (this.phase >= sampleRate) {
        const sample = Math.max(-32768, Math.min(32767, this.sum / this.count * 32767));
        while (this.phase >= sampleRate) {
          this.phase -= sampleRate;
          this.frame[this.offset++] = sample;
          if (this.offset === this.frame.length) {
            this.port.postMessage(this.frame.buffer, [this.frame.buffer]);
            this.frame = new Int16Array(1600);
            this.offset = 0;
          }
        }
        this.sum = 0;
        this.count = 0;
      }
    }
    return true;
  }
}
registerProcessor('xanode-voice-capture', VoiceCapture);
