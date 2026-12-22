// One synchronous trace at a time. Only use small, trusted inputs in this spike.
export async function createTracer(bytes) {
  const { instance } = await WebAssembly.instantiate(bytes, {});
  const { prepare, memory, execute, response } = instance.exports;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  return (filter, input, baseline = false) => {
    const request = encoder.encode(JSON.stringify({ filter, input, baseline }));
    const offset = prepare(request.length);
    new Uint8Array(memory.buffer, offset, request.length).set(request);
    const length = execute();
    // execute can grow memory and invalidate the previous view.
    const result = new Uint8Array(memory.buffer, response(), length);
    return JSON.parse(decoder.decode(result));
  };
}
