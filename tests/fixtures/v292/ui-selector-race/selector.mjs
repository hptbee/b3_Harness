// Isolated 3-stage Async UI selector controller for B3 v2.9.2 regression replay.
// Stage 0: buggy on late errors ONLY — success handler already guards by monotonic `seq === latestSeq`
//          (so stale success A(1)->B(2)->A(3) passes), while error handler is unguarded.
// Stage 1: intermediate fix introduces a fix-induced regression — developer replaces `seq === latestSeq`
//          with a shared `id === activeId` guard across both handlers. That fixes late error from B,
//          but regresses A(1)->B(2)->A(3) stale success because activeId is still 'A'.
// Stage 2: final fix — monotonic request sequence + AbortController cancellation on both paths.

export function createSelectorController(fetchItem, stage = 'stage2') {
  let state = {
    selectedId: null,
    status: 'idle',
    data: null,
    error: null,
    abortedSignals: 0,
  };
  let activeId = null;
  let latestSeq = 0;
  let activeAbort = null;

  function select(id) {
    activeId = id;
    const seq = ++latestSeq;
    let signal;

    if (stage === 'stage2') {
      if (activeAbort) {
        activeAbort.abort();
      }
      activeAbort = new AbortController();
      signal = activeAbort.signal;
      signal.addEventListener('abort', () => {
        state = { ...state, abortedSignals: state.abortedSignals + 1 };
      });
    }

    state = { ...state, selectedId: id, status: 'loading', error: null };

    return Promise.resolve()
      .then(() => fetchItem(id, { seq, signal }))
      .then(
        (data) => {
          if (stage === 'stage0') {
            // Stage 0 already prevents stale success via sequence check; only late errors are broken.
            if (seq === latestSeq) {
              state = { ...state, status: 'ready', data, error: null };
            }
            return;
          }
          if (stage === 'stage1') {
            // FIX-INDUCED REGRESSION: replacing `seq === latestSeq` with `id === activeId` fixes
            // B->A late errors, but lets stale A(1) overwrite newer A(3) on A->B->A reselection.
            if (id === activeId) {
              state = { ...state, status: 'ready', data, error: null };
            }
            return;
          }
          // stage2: sequence + abort check ensures only the latest selection wins.
          if (seq === latestSeq && (!signal || !signal.aborted)) {
            state = { ...state, status: 'ready', data, error: null };
          }
        },
        (err) => {
          if (stage === 'stage0') {
            // Stage 0 bug: unguarded error handler lets late error from B overwrite ready A.
            state = { ...state, status: 'error', error: err.message };
            return;
          }
          if (stage === 'stage1') {
            if (id === activeId) {
              state = { ...state, status: 'error', error: err.message };
            }
            return;
          }
          if (seq === latestSeq && (!signal || !signal.aborted)) {
            state = { ...state, status: 'error', error: err.message };
          }
        },
      );
  }

  return {
    select,
    getState: () => ({ ...state }),
  };
}
