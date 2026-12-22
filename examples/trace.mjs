// One synchronous trace at a time. Only use small, trusted inputs with this adapter.
export async function createTracer(bytes) {
  const { instance } = await WebAssembly.instantiate(bytes, {});
  const { prepare, memory, execute, response } = instance.exports;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  return (filter, input, settings = {}) => {
    const { baseline = false, ...options } =
      typeof settings === 'boolean' ? { baseline: settings } : settings;
    const request = encoder.encode(JSON.stringify({ filter, input, baseline, options }));
    const offset = prepare(request.length);
    new Uint8Array(memory.buffer, offset, request.length).set(request);
    const length = execute();
    // execute can grow memory and invalidate the previous view.
    const result = new Uint8Array(memory.buffer, response(), length);
    return JSON.parse(decoder.decode(result));
  };
}
