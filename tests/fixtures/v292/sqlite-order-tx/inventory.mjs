// Isolated 3-stage SQLite transactional reservation store for B3 v2.9.2 regression replay.
// Uses Node's built-in `node:sqlite` (zero external dependencies).
// Stage 0: buggy (no transaction -> partial stock decrement leaks on order insert failure).
// Stage 1: intermediate fix (adds transaction rollback, but checks stock BEFORE idempotency key ->
//          replaying a previously successful request at zero stock incorrectly rejects OUT_OF_STOCK).
// Stage 2: final fix (checks idempotency key inside transaction BEFORE stock check, then commits/rolls back).

export function initOrderSchema(db) {
  db.exec(`
    CREATE TABLE inventory (
      sku TEXT PRIMARY KEY,
      stock INTEGER NOT NULL CHECK (stock >= 0)
    );
    CREATE TABLE orders (
      idempotency_key TEXT PRIMARY KEY,
      sku TEXT NOT NULL,
      qty INTEGER NOT NULL,
      status TEXT NOT NULL
    );
  `);
}

export function createOrderStore(db, stage = 'stage2') {
  const getInv = db.prepare('SELECT stock FROM inventory WHERE sku = ?');
  const decInv = db.prepare('UPDATE inventory SET stock = stock - ? WHERE sku = ?');
  const getOrd = db.prepare(
    'SELECT idempotency_key, sku, qty, status FROM orders WHERE idempotency_key = ?',
  );
  const insOrd = db.prepare(
    'INSERT INTO orders (idempotency_key, sku, qty, status) VALUES (?, ?, ?, ?)',
  );

  function reserveOrder({ key, sku, qty, failAfterDecrement = false }) {
    if (stage === 'stage0') {
      const existing = getOrd.get(key);
      if (existing) {
        return { ok: true, idempotent: true, order: existing };
      }
      const inv = getInv.get(sku);
      if (!inv || inv.stock < qty) {
        return { ok: false, error: 'OUT_OF_STOCK' };
      }
      // BUG: No transaction -> if failure occurs after decrement, stock is leaked.
      decInv.run(qty, sku);
      if (failAfterDecrement) {
        throw new Error('simulated failure after stock decrement');
      }
      insOrd.run(key, sku, qty, 'RESERVED');
      return { ok: true, idempotent: false, order: getOrd.get(key) };
    }

    db.exec('BEGIN IMMEDIATE');
    try {
      if (stage === 'stage1') {
        // BUG: Stock checked BEFORE idempotency lookup. Replaying a succeeded order when stock is
        // now 0 incorrectly returns OUT_OF_STOCK instead of the prior succeeded order.
        const inv = getInv.get(sku);
        if (!inv || inv.stock < qty) {
          db.exec('ROLLBACK');
          return { ok: false, error: 'OUT_OF_STOCK' };
        }
        const existing = getOrd.get(key);
        if (existing) {
          db.exec('COMMIT');
          return { ok: true, idempotent: true, order: existing };
        }
      } else {
        // stage2: Idempotency lookup FIRST inside transaction, then stock check.
        const existing = getOrd.get(key);
        if (existing) {
          db.exec('COMMIT');
          return { ok: true, idempotent: true, order: existing };
        }
        const inv = getInv.get(sku);
        if (!inv || inv.stock < qty) {
          db.exec('ROLLBACK');
          return { ok: false, error: 'OUT_OF_STOCK' };
        }
      }

      decInv.run(qty, sku);
      if (failAfterDecrement) {
        throw new Error('simulated failure after stock decrement');
      }
      insOrd.run(key, sku, qty, 'RESERVED');
      db.exec('COMMIT');
      return { ok: true, idempotent: false, order: getOrd.get(key) };
    } catch (err) {
      db.exec('ROLLBACK');
      throw err;
    }
  }

  return {
    reserveOrder,
    getStock: (sku) => getInv.get(sku)?.stock ?? null,
    countOrders: () => db.prepare('SELECT COUNT(*) AS n FROM orders').get().n,
  };
}
