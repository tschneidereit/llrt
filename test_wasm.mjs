// Quick wasm module tests
const results = [];

// 1. Buffer
try {
    const buf = Buffer.from('hello world');
    const hex = buf.toString('hex');
    const back = Buffer.from(hex, 'hex').toString();
    results.push(['Buffer', back === 'hello world']);
} catch (e) { results.push(['Buffer', false, e.message]); }

// 2. URL
try {
    const u = new URL('https://example.com:8080/path?q=1#hash');
    results.push(['URL', u.hostname === 'example.com' && u.port === '8080' && u.pathname === '/path']);
} catch (e) { results.push(['URL', false, e.message]); }

// 3. crypto.randomUUID
try {
    const id = crypto.randomUUID();
    results.push(['crypto.randomUUID', /^[0-9a-f-]{36}$/.test(id)]);
} catch (e) { results.push(['crypto.randomUUID', false, e.message]); }

// 4. TextEncoder/TextDecoder
try {
    const enc = new TextEncoder();
    const dec = new TextDecoder();
    const bytes = enc.encode('Hello');
    const str = dec.decode(bytes);
    results.push(['TextEncoder/Decoder', str === 'Hello']);
} catch (e) { results.push(['TextEncoder/Decoder', false, e.message]); }

// 5. setTimeout/clearTimeout
try {
    let called = false;
    const id = setTimeout(() => { called = true; }, 1);
    clearTimeout(id);
    results.push(['setTimeout/clearTimeout', typeof id === 'number']);
} catch (e) { results.push(['setTimeout/clearTimeout', false, e.message]); }

// 6. JSON
try {
    const obj = { a: 1, b: [2, 3], c: { d: true } };
    const str = JSON.stringify(obj);
    const parsed = JSON.parse(str);
    results.push(['JSON', parsed.a === 1 && parsed.b[1] === 3 && parsed.c.d === true]);
} catch (e) { results.push(['JSON', false, e.message]); }

// 7. Events
try {
    const { EventEmitter } = await import('node:events');
    let received = null;
    const ee = new EventEmitter();
    ee.on('test', (val) => { received = val; });
    ee.emit('test', 42);
    results.push(['EventEmitter', received === 42]);
} catch (e) { results.push(['EventEmitter', false, e.message]); }

// 8. assert
try {
    const assert = await import('node:assert');
    const assertExport = assert.default ?? assert;
    const strictEqual = assertExport.strictEqual || assert.strictEqual;
    if (typeof strictEqual !== 'function') {
        throw new Error('strictEqual export missing');
    }
    strictEqual(1, 1);
    let threw = false;
    try { strictEqual(1, 2); } catch (e) { threw = true; }
    results.push(['assert', threw]);
} catch (e) { results.push(['assert', false, e.message]); }

// 9. util.format
try {
    const util = await import('node:util');
    const fmt = util.format('hello %s %d', 'world', 42);
    results.push(['util.format', fmt === 'hello world 42']);
} catch (e) { results.push(['util.format', false, e.message]); }

// 10. string_decoder
try {
    const { StringDecoder } = await import('node:string_decoder');
    const dec = new StringDecoder('utf8');
    results.push(['StringDecoder', dec.write(Buffer.from('hello')) === 'hello']);
} catch (e) { results.push(['StringDecoder', false, e.message]); }

// 11. process.arch
try {
    results.push(['process.arch', typeof process.arch === 'string' && process.arch.length > 0]);
} catch (e) { results.push(['process.arch', false, e.message]); }

// 12. fs.readFileSync
try {
    const fs = await import('node:fs');
    const content = fs.readFileSync('fixtures/hello.txt', 'utf8');
    results.push(['fs.readFileSync', content.includes('hello')]);
} catch (e) { results.push(['fs.readFileSync', false, e.message]); }

// 13. path
try {
    const path = await import('node:path');
    results.push(['path', path.join('a', 'b') === 'a/b' && path.extname('f.js') === '.js']);
} catch (e) { results.push(['path', false, e.message]); }

// 14. fetch (HTTP GET)
try {
    const r = await fetch('https://httpbin.org/get');
    const d = await r.json();
    results.push(['fetch GET', d.url === 'https://httpbin.org/get']);
} catch (e) { results.push(['fetch GET', false, e.message]); }

// 15. fetch (HTTP POST)
try {
    const r = await fetch('https://httpbin.org/post', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ test: true }),
    });
    const d = await r.json();
    results.push(['fetch POST', JSON.parse(d.data).test === true]);
} catch (e) { results.push(['fetch POST', false, e.message]); }

// 16. crypto.subtle
try {
    const data = new TextEncoder().encode('hello');
    const hash = await crypto.subtle.digest('SHA-256', data);
    const hex = Buffer.from(hash).toString('hex');
    results.push(['crypto.subtle.digest', hex === '2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824']);
} catch (e) { results.push(['crypto.subtle.digest', false, e.message]); }

// Print results
let pass = 0, fail = 0;
for (const [name, ok, err] of results) {
    if (ok) { pass++; console.log('  PASS: ' + name); }
    else { fail++; console.log('  FAIL: ' + name + (err ? ' - ' + err : '')); }
}
console.log('\n' + pass + '/' + (pass + fail) + ' passed');
