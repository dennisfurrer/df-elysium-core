// Compiles ../core's el1read and el1write to WebAssembly, then the TypeScript around it, into dist.
// Needs Rust with the wasm32-unknown-unknown target, and wasm-bindgen's CLI in the version below.
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const at = (...path) => join(root, ...path);
const run = (command, args, cwd = root) => execFileSync(command, args, { cwd, stdio: 'inherit' });
const require = createRequire(import.meta.url);

const manifest = readFileSync(at('wasm/Cargo.toml'), 'utf8');
const wanted = manifest.match(/^wasm-bindgen = "=(.+)"$/m)[1];
let found = 'none';
try {
  found = execFileSync('wasm-bindgen', ['--version'], { encoding: 'utf8' }).trim().split(' ')[1];
} catch {}
if (found !== wanted) {
  console.error(`wasm-bindgen ${wanted} is needed, found ${found}: cargo install wasm-bindgen-cli --version ${wanted} --locked`);
  process.exit(1);
}

rmSync(at('dist'), { recursive: true, force: true });
mkdirSync(at('dist/wasm'), { recursive: true });

run('cargo', ['build', '--release', '--locked', '--target', 'wasm32-unknown-unknown'], at('wasm'));
run('wasm-bindgen', [
  '--target', 'web', '--omit-default-module-path', '--out-dir', at('dist/wasm'), '--out-name', 'el1',
  at('wasm/target/wasm32-unknown-unknown/release/df_elysium_core_js.wasm'),
]);
rmSync(at('dist/wasm/el1_bg.wasm.d.ts'));

// Only what every engine since 2022 runs.
const features = ['bulk-memory', 'bulk-memory-opt', 'reference-types', 'nontrapping-float-to-int', 'sign-ext', 'mutable-globals', 'multivalue', 'call-indirect-overlong'];
const wasm = at('dist/wasm/el1_bg.wasm');
run(process.execPath, [
  join(dirname(require.resolve('binaryen/package.json')), 'bin/wasm-opt'),
  '-Oz', ...features.map((feature) => `--enable-${feature}`), wasm, '-o', wasm,
]);

// Inside the JavaScript, so there is no file to find, fetch or await. Workers take the file: they do not
// compile bytes at run time.
const bytes = readFileSync(wasm);
writeFileSync(at('dist/wasm/module.js'), `export const module = Uint8Array.from(atob('${bytes.toString('base64')}'), (c) => c.charCodeAt(0));\n`);
writeFileSync(at('dist/wasm/module.workerd.js'), `export { default as module } from './el1_bg.wasm';\n`);
writeFileSync(at('dist/wasm/module.d.ts'), `export declare const module: Uint8Array<ArrayBuffer>;\n`);

run(process.execPath, [join(dirname(require.resolve('typescript/package.json')), 'bin/tsc'), '-p', at()]);
console.log(`dist: ${(bytes.length / 1024).toFixed(0)} KB of WebAssembly`);
