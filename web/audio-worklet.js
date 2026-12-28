// Stereo ring-buffer AudioWorkletProcessor that streams 44.1 kHz interleaved
// f32 PCM from the Rust Wasm engine and resamples cleanly to the AudioContext rate.
class RexAudioProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.srcRate = 44100;
    this.capFrames = 16384;
    this.mask = this.capFrames - 1;
    this.left = new Float32Array(this.capFrames);
    this.right = new Float32Array(this.capFrames);
    this.readIdx = 0;
    this.writeIdx = 0;
    this.buffered = 0;
    this.frac = 0;
    this.step = this.srcRate / sampleRate;
    this.notifyCount = 0;

    this.port.onmessage = (ev) => {
      const data = ev.data;
      if (!data || !data.pcm) return;
      const pcm = new Float32Array(data.pcm);
      const frames = pcm.length >> 1;
      for (let i = 0; i < frames; i++) {
        if (this.buffered >= this.capFrames) {
          this.readIdx = (this.readIdx + 1) & this.mask;
          this.buffered--;
        }
        this.left[this.writeIdx] = pcm[i * 2];
        this.right[this.writeIdx] = pcm[i * 2 + 1];
        this.writeIdx = (this.writeIdx + 1) & this.mask;
        this.buffered++;
      }
    };
  }

  process(_inputs, outputs) {
    const out = outputs[0];
    if (!out || out.length === 0) return true;
    const outL = out[0];
    const outR = out[1] || out[0];
    const n = outL.length;

    if (this.step === 1) {
      for (let i = 0; i < n; i++) {
        if (this.buffered > 0) {
          outL[i] = this.left[this.readIdx];
          outR[i] = this.right[this.readIdx];
          this.readIdx = (this.readIdx + 1) & this.mask;
          this.buffered--;
        } else {
          outL[i] = 0;
          outR[i] = 0;
        }
      }
    } else {
      for (let i = 0; i < n; i++) {
        if (this.buffered > 1) {
          const i0 = this.readIdx;
          const i1 = (i0 + 1) & this.mask;
          const f = this.frac;
          outL[i] = this.left[i0] + (this.left[i1] - this.left[i0]) * f;
          outR[i] = this.right[i0] + (this.right[i1] - this.right[i0]) * f;
          this.frac += this.step;
          while (this.frac >= 1 && this.buffered > 0) {
            this.frac -= 1;
            this.readIdx = (this.readIdx + 1) & this.mask;
            this.buffered--;
          }
        } else if (this.buffered === 1) {
          outL[i] = this.left[this.readIdx];
          outR[i] = this.right[this.readIdx];
          this.readIdx = (this.readIdx + 1) & this.mask;
          this.buffered--;
          this.frac = 0;
        } else {
          outL[i] = 0;
          outR[i] = 0;
        }
      }
    }

    this.notifyCount++;
    if (this.buffered < 3072 || this.notifyCount >= 4) {
      this.notifyCount = 0;
      this.port.postMessage({ buffered: this.buffered });
    }
    return true;
  }
}

registerProcessor('rex-audio-processor', RexAudioProcessor);
