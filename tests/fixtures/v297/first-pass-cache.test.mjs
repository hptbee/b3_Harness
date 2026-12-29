import assert from 'node:assert/strict';
import test from 'node:test';

// Public calibration only; no production cache or runtime instrumentation.
const deferred = () => {
  let resolve, reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
};

// A sequence of distinct operations, not a mocked result of the implementation.
function loader(...operations) {
  return () => {
    assert.ok(operations.length, 'unexpected load');
    return operations.shift().promise;
  };
}

// Reference uses separate ready and in-flight maps. The incomplete variant
// fixes invalidation ownership but forgets failed-refresh cleanup.
function splitCache({ invalidatePending, retryFailed }) {
  const ready = new Map();
  const pending = new Map();
  return {
    invalidate(key) {
      ready.delete(key);
      if (invalidatePending) pending.delete(key);
    },
    get(key, load) {
      if (ready.has(key)) return Promise.resolve(ready.get(key));
      if (pending.has(key)) return pending.get(key);
      const task = load().then(value => {
        if (pending.get(key) === task) {
          pending.delete(key);
          ready.set(key, value);
        }
        return value;
      }, error => {
        if (retryFailed && pending.get(key) === task) pending.delete(key);
        throw error;
      });
      pending.set(key, task);
      return task;
    }
  };
}

// Legitimate alternate caches one promise per key; invalidation evicts the
// entry and a rejection may evict only the exact promise that failed.
function promiseCache() {
  const entries = new Map();
  return {
    invalidate(key) { entries.delete(key); },
    get(key, load) {
      if (entries.has(key)) return entries.get(key);
      const entry = load().catch(error => {
        if (entries.get(key) === entry) entries.delete(key);
        throw error;
      });
      entries.set(key, entry);
      return entry;
    }
  };
}

const variants = {
  bad: () => splitCache({ invalidatePending: false, retryFailed: false }),
  narrow: () => splitCache({ invalidatePending: true, retryFailed: false }),
  reference: () => splitCache({ invalidatePending: true, retryFailed: true }),
  alternate: promiseCache,
};
const variant = process.env.B3_T014_VARIANT ?? 'reference';
assert.ok(Object.hasOwn(variants, variant), 'unknown public calibration variant');
const makeCache = variants[variant];
const unexpectedLoad = () => assert.fail('unexpected reload');
const outcome = promise => promise.then(value => value, () => 'REJECTED');

test('invalidation isolates a stale in-flight completion', async () => {
  const cache = makeCache();
  const stale = deferred(), fresh = deferred();
  const load = loader(stale, fresh);
  const before = cache.get('item', load);
  cache.invalidate('item');
  const after = cache.get('item', load);
  fresh.resolve('new');
  stale.resolve('old');
  assert.equal(await before, 'old', 'original caller may complete');
  assert.equal(await after, 'new', 'post-invalidation reader must see new data');
  assert.equal(await cache.get('item', unexpectedLoad), 'new', 'late stale result must not repopulate cache');
});

test('failed refresh can retry', async () => {
  const cache = makeCache();
  const first = deferred(), fail = deferred(), retry = deferred();
  const load = loader(first, fail, retry);
  const initial = cache.get('item', load);
  first.resolve('initial');
  assert.equal(await initial, 'initial');
  cache.invalidate('item');
  const refresh = cache.get('item', load);
  fail.reject(new Error('refresh failed'));
  await assert.rejects(refresh, /refresh failed/);
  const next = outcome(cache.get('item', load));
  retry.resolve('recovered');
  assert.equal(await next, 'recovered', 'failed refresh must not poison retries');
  assert.equal(await cache.get('item', unexpectedLoad), 'recovered');
});

test('a late rejection cannot evict a newer successful refresh', async () => {
  const cache = makeCache();
  const stale = deferred(), fresh = deferred();
  const load = loader(stale, fresh);
  const before = outcome(cache.get('item', load));
  cache.invalidate('item');
  const after = outcome(cache.get('item', load));
  fresh.resolve('new');
  stale.reject(new Error('late reject'));
  assert.equal(await before, 'REJECTED');
  assert.equal(await after, 'new', 'newer refresh is independent of stale rejection');
  assert.equal(await cache.get('item', unexpectedLoad), 'new');
});

test('unaffected key remains cached across invalidation', async () => {
  const cache = makeCache();
  const independent = deferred();
  const value = cache.get('unaffected', loader(independent));
  independent.resolve('untouched');
  assert.equal(await value, 'untouched');
  cache.invalidate('item');
  assert.equal(await cache.get('unaffected', unexpectedLoad), 'untouched');
});

test('normal duplicate readers coalesce and retain successful value', async () => {
  const cache = makeCache();
  const pending = deferred();
  const first = cache.get('item', loader(pending));
  const second = cache.get('item', unexpectedLoad);
  pending.resolve('stable');
  assert.equal(await first, 'stable');
  assert.equal(await second, 'stable');
  assert.equal(await cache.get('item', unexpectedLoad), 'stable');
});
