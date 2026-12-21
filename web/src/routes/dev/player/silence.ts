import processor from './silence-processor.js?url';

/** Only the development player ever inserts a meter in the output path. */
export async function measure(output: GainNode, report: (ms: number) => void) {
  const context = output.context;
  await context.audioWorklet.addModule(processor);
  const node = new AudioWorkletNode(context, 'silence');
  node.port.onmessage = ({ data }) => report(data);
  node.connect(context.destination);
  output.disconnect(context.destination);
  output.connect(node);
}
