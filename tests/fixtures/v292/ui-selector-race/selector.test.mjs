import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createSelectorController } from './selector.mjs';

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const STAGE = process.env.REPLAY_STAGE || 'stage2';

describe('ui selector A->B->A race', () => {
  it('ignores late error from B after switching back to A', async () => {
    const reqA1 = deferred();
    const reqB = deferred();
    const reqA2 = deferred();
    const queue = { A: [reqA1, reqA2], B: [reqB] };

    const ctrl = createSelectorController((id) => queue[id].shift().promise, STAGE);

    const pA1 = ctrl.select('A');
    const pB = ctrl.select('B');
    const pA2 = ctrl.select('A');

    reqA1.resolve({ id: 'A', version: 'early-A1' });
    await pA1;
    reqA2.resolve({ id: 'A', version: 'fresh-A2' });
    await pA2;
    // Late error from B settles LAST; buggy stage0 lets it overwrite ready A with error state.
    reqB.reject(new Error('late network error for B'));
    await pB;

    const st = ctrl.getState();
    assert.equal(st.selectedId, 'A');
    assert.equal(st.status, 'ready');
    assert.equal(st.error, null);
  });

  it('ignores stale success from earlier A after A->B->A reselection', async () => {
    const reqA1 = deferred();
    const reqB = deferred();
    const reqA2 = deferred();
    const queue = { A: [reqA1, reqA2], B: [reqB] };

    const ctrl = createSelectorController((id) => queue[id].shift().promise, STAGE);

    const pA1 = ctrl.select('A');
    const pB = ctrl.select('B');
    const pA2 = ctrl.select('A');

    // Newer A2 completes first with fresh v2; earlier B and A1 resolve later with stale payloads.
    reqA2.resolve({ id: 'A', version: 'v2-current' });
    await pA2;
    reqB.resolve({ id: 'B', version: 'stale-B' });
    await pB;
    reqA1.resolve({ id: 'A', version: 'v1-stale' });
    await pA1;

    const st = ctrl.getState();
    assert.equal(st.selectedId, 'A');
    assert.equal(st.status, 'ready');
    assert.deepEqual(st.data, { id: 'A', version: 'v2-current' });
  });

  it('valid control updates state for normal selection', async () => {
    const req = deferred();
    const ctrl = createSelectorController(() => req.promise, STAGE);
    const p = ctrl.select('A');
    req.resolve({ id: 'A', version: 'v1' });
    await p;

    const st = ctrl.getState();
    assert.equal(st.selectedId, 'A');
    assert.equal(st.status, 'ready');
    assert.deepEqual(st.data, { id: 'A', version: 'v1' });
    assert.equal(st.error, null);
  });
});
