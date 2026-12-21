// The worklet runs in its own global scope, outside the window DOM types.
/**
 * @typedef {{
 *   AudioWorkletProcessor: new () => {port: MessagePort},
 *   sampleRate: number,
 *   registerProcessor: (name: string, processor: new () => {port: MessagePort}) => void
 * }} WorkletScope
 */
const worklet = /** @type {WorkletScope} */ (/** @type {unknown} */ (globalThis));

/** Pass through every channel and count adjacent silent frames after the first audible frame. */
class SilenceProcessor extends worklet.AudioWorkletProcessor {
  started = false;
  run = 0;
  longest = 0;
  blocks = 0;
  /**
   * @param {Float32Array[][]} inputs
   * @param {Float32Array[][]} outputs
   */
  process(inputs, outputs) {
    const [input] = inputs,
      [output] = outputs;
    for (let channel = 0; channel < output.length; channel++) {
      if (input[channel]) output[channel].set(input[channel]);
    }
    for (let frame = 0; frame < output[0].length; frame++) {
      let audible = false;
      for (const channel of output) {
        if (Math.abs(channel[frame]) >= 0.0001) audible = true;
      }
      if (audible) {
        this.started = true;
        this.run = 0;
      } else if (this.started) {
        this.longest = Math.max(this.longest, ++this.run);
      }
    }
    if (this.started && ++this.blocks % 32 === 0)
      this.port.postMessage((this.longest * 1000) / worklet.sampleRate);
    return true;
  }
}
worklet.registerProcessor('silence', SilenceProcessor);
