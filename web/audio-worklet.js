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
    this.lastL = 0;
    this.lastR = 0;
    this.ackedFrames = 0;
    this.inUnderrun = false;
    this.fadeIn = 0;

    this.port.onmessage = (ev) => {
      const data = ev.data;
      if (!data) return;
      if (data.clear) {
        this.readIdx = 0;
        this.writeIdx = 0;
        this.buffered = 0;
        this.frac = 0;
        this.lastL = 0;
        this.lastR = 0;
        this.inUnderrun = true;
        this.fadeIn = 0;
        if (typeof data.acked === 'number') this.ackedFrames = data.acked;
        this.port.postMessage({ buffered: 0, acked: this.ackedFrames });
        return;
      }
      if (!data.pcm) return;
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
      this.ackedFrames += frames;
    };
  }

  process(_inputs, outputs) {
    const out = outputs[0];
    if (!out || out.length === 0) return true;
    const outL = out[0];
    const outR = out[1] || out[0];
    const n = outL.length;

    const applySample = (i, l, r) => {
      if (this.inUnderrun) {
        this.inUnderrun = false;
        this.fadeIn = 64;
      }
      let g = 1.0;
      if (this.fadeIn > 0) {
        g = (65 - this.fadeIn) / 64.0;
        this.fadeIn--;
      }
      this.lastL = l * g;
      this.lastR = r * g;
      outL[i] = this.lastL;
      outR[i] = this.lastR;
    };

    if (this.step === 1) {
      for (let i = 0; i < n; i++) {
        if (this.buffered > 0) {
          applySample(i, this.left[this.readIdx], this.right[this.readIdx]);
          this.readIdx = (this.readIdx + 1) & this.mask;
          this.buffered--;
        } else {
          this.inUnderrun = true;
          this.lastL *= 0.985;
          this.lastR *= 0.985;
          outL[i] = this.lastL;
          outR[i] = this.lastR;
        }
      }
    } else {
      for (let i = 0; i < n; i++) {
        if (this.buffered > 1 && this.frac < 1) {
          const i0 = this.readIdx;
          const i1 = (i0 + 1) & this.mask;
          const f = this.frac;
          applySample(
            i,
            this.left[i0] + (this.left[i1] - this.left[i0]) * f,
            this.right[i0] + (this.right[i1] - this.right[i0]) * f
          );
          this.frac += this.step;
          while (this.frac >= 1 && this.buffered > 0) {
            this.frac -= 1;
            this.readIdx = (this.readIdx + 1) & this.mask;
            this.buffered--;
          }
        } else if (this.buffered > 0 && this.frac >= 1) {
          while (this.frac >= 1 && this.buffered > 0) {
            this.frac -= 1;
            this.readIdx = (this.readIdx + 1) & this.mask;
            this.buffered--;
          }
          if (this.buffered > 0) {
            applySample(i, this.left[this.readIdx], this.right[this.readIdx]);
          } else {
            this.inUnderrun = true;
            this.frac = 0;
            this.lastL *= 0.985;
            this.lastR *= 0.985;
            outL[i] = this.lastL;
            outR[i] = this.lastR;
          }
        } else if (this.buffered === 1) {
          applySample(i, this.left[this.readIdx], this.right[this.readIdx]);
          this.readIdx = (this.readIdx + 1) & this.mask;
          this.buffered--;
          this.frac = 0;
        } else {
          this.inUnderrun = true;
          this.frac = 0;
          this.lastL *= 0.985;
          this.lastR *= 0.985;
          outL[i] = this.lastL;
          outR[i] = this.lastR;
        }
      }
    }

    this.notifyCount++;
    if (this.notifyCount >= 12 || (this.buffered < 1024 && this.notifyCount >= 4)) {
      this.notifyCount = 0;
      this.port.postMessage({ buffered: this.buffered, acked: this.ackedFrames });
    }
    return true;
  }
}

registerProcessor('rex-audio-processor', RexAudioProcessor);
