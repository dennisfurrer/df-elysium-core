import { module } from '#module';
import { initSync } from './wasm/el1.js';

// Compiled from bytes in the package, or by the runtime on Workers. Both take well under a frame.
initSync({ module });

export * from './wasm/el1.js';
