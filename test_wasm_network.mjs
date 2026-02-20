// Focused WASI network smoke checks
const results = [];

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
