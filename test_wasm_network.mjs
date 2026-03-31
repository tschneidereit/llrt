// Focused WASI network smoke checks
const results = [];

// dns.lookup localhost
try {
    const dns = await import('node:dns');
    const result = await new Promise((resolve, reject) => {
        dns.lookup('localhost', (err, address, family) => {
            if (err) reject(err);
            else resolve({ address, family });
        });
    });
    results.push(['dns.lookup localhost', result.family === 4 || result.family === 6]);
} catch (e) { results.push(['dns.lookup localhost', false, e.message]); }

// dns.lookup localhost ipv4
try {
    const dns = await import('node:dns');
    const result = await new Promise((resolve, reject) => {
        dns.lookup('localhost', 4, (err, address, family) => {
            if (err) reject(err);
            else resolve({ address, family });
        });
    });
    results.push(['dns.lookup localhost v4', result.family === 4]);
} catch (e) { results.push(['dns.lookup localhost v4', false, e.message]); }

// fetch GET
try {
    const r = await fetch('https://httpbin.org/get');
    const d = await r.json();
    results.push(['fetch GET', d.url === 'https://httpbin.org/get']);
} catch (e) { results.push(['fetch GET', false, e.message]); }

// fetch POST
try {
    const r = await fetch('https://httpbin.org/post', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ test: true }),
    });
    const d = await r.json();
    results.push(['fetch POST', JSON.parse(d.data).test === true]);
} catch (e) { results.push(['fetch POST', false, e.message]); }

let pass = 0, fail = 0;
for (const [name, ok, err] of results) {
    if (ok) { pass++; console.log('  PASS: ' + name); }
    else { fail++; console.log('  FAIL: ' + name + (err ? ' - ' + err : '')); }
}
console.log('\n' + pass + '/' + (pass + fail) + ' passed');
if (fail > 0) {
    throw new Error(`WASI network smoke failed: ${fail} test(s)`);
}
