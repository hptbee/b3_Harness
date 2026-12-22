// Isolated 3-stage Async UI selector controller for B3 v2.9.2 regression replay.
// Stage 0: buggy (no race/cancellation guard: late error from B and stale A both corrupt state).
// Stage 1: intermediate fix (guards late error by activeId, but still checks activeId instead of
//          request sequence on success -> reselecting A lets stale earlier A overwrite newer A).
// Stage 2: final fix (monotonic request sequence + AbortController cancellation).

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
            state = { ...state, status: 'ready', data, error: null };
            return;
          }
          if (stage === 'stage1') {
            // BUG: checking id === activeId fixes B->A mismatch, but fails on A(1)->B(2)->A(3)
            // when stale A(1) resolves AFTER newer A(3) because activeId is still 'A'.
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
