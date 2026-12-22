import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { DatabaseSync } from 'node:sqlite';
import { initOrderSchema, createOrderStore } from './inventory.mjs';

const STAGE = process.env.REPLAY_STAGE || 'stage2';

function makeStore(initialStock) {
  const db = new DatabaseSync(':memory:');
  initOrderSchema(db);
  db.prepare('INSERT INTO inventory (sku, stock) VALUES (?, ?)').run('SKU-1', initialStock);
  return { db, store: createOrderStore(db, STAGE) };
}

describe('sqlite order transaction and idempotent retry', () => {
  it('rolls back stock decrement after partial write failure', () => {
    const { db, store } = makeStore(1);
    try {
      assert.throws(
        () => store.reserveOrder({ key: 'ord-fail', sku: 'SKU-1', qty: 1, failAfterDecrement: true }),
        /simulated failure/,
      );
      assert.equal(store.getStock('SKU-1'), 1, 'stock must remain intact after rollback');
      assert.equal(store.countOrders(), 0, 'failed order must not be persisted');
    } finally {
      db.close();
    }
  });

  it('replays previously successful request at zero stock with exactly one effect', () => {
    const { db, store } = makeStore(1);
    try {
      const first = store.reserveOrder({ key: 'ord-1', sku: 'SKU-1', qty: 1 });
      assert.equal(first.ok, true);
      assert.equal(store.getStock('SKU-1'), 0);

      // Replay same idempotency key now that stock is 0: must return prior success with 1 effect.
      const replay = store.reserveOrder({ key: 'ord-1', sku: 'SKU-1', qty: 1 });
      assert.equal(replay.ok, true, 'replayed succeeded request must not fail OUT_OF_STOCK');
      assert.equal(replay.idempotent, true);
      assert.equal(replay.order.idempotency_key, 'ord-1');
      assert.equal(store.getStock('SKU-1'), 0);
      assert.equal(store.countOrders(), 1);
    } finally {
      db.close();
    }
  });

  it('rejects brand-new request when stock is zero', () => {
    const { db, store } = makeStore(1);
    try {
      const first = store.reserveOrder({ key: 'ord-1', sku: 'SKU-1', qty: 1 });
      assert.equal(first.ok, true);
      const second = store.reserveOrder({ key: 'ord-2', sku: 'SKU-1', qty: 1 });
      assert.equal(second.ok, false);
      assert.equal(second.error, 'OUT_OF_STOCK');
      assert.equal(store.getStock('SKU-1'), 0);
      assert.equal(store.countOrders(), 1);
    } finally {
      db.close();
    }
  });
});
