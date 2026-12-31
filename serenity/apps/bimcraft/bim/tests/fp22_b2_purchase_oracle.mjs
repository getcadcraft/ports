// Node oracle for purchase.js (BimCraft 0.17.0). Writes data/fp22_b2_purchase_oracle.json:
//   node tests/fp22_b2_purchase_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
import { imp, run, save } from './fp22_b2_lib.mjs';
const P = await imp('purchase.js');
for (const s of ['1 234,50', '1,234.50', '$1234.5', '1234', '', '-', '-5', '12.345.678', '1.234.567,89', '1,234,567', '1,5', '1,50', '1,505', 'abc', '99999999999.99', '1e3', '0', '0.005', '0.004', '1.2.3,4,5', ',5', '.5', '5,', '5.', '€ 12,00', '1-2', null, undefined, 12.5, '1,23,45', '1.234,5', '12,345.6,7']) run('parsePrice', [s], P.parsePrice);
for (const s of ['14', '14 days', '2 weeks', '3 wk', '1 month', '1,5 w', '0.5 mo', ' 7 D ', '7d', '1 yr', '', 'x', '3651', '3650', '520 w', '2.5', '1.', '.5', '12 wks', '1 mo', '3 months', '4 WEEK', null, undefined, 14, '１４', '1 week 2', '2 weekss', '5 m ', '1\u00a0w']) run('parseLeadDays', [s], P.parseLeadDays);
for (const [d, n] of [['2024-02-28', 1], ['2024-02-28', 2], ['2023-12-31', 1], ['2024-01-01', -1], ['2024-03-01', -1], ['2024-01-31', 30], ['2024-12-25', 365], ['2024-12-25', 366], ['2024-01-01', 0], ['2024-01-01', 1.9], ['2024-01-10', -1.5], ['2024-02-30', 0], ['2024-02-31', 0], ['2024-04-31', 1], ['2024-01-01', '14'], ['2024-01-01', NaN], ['2024-13-01', 1], ['x', 1], ['0001-01-01', 1], ['9999-12-31', 1], ['2000-02-29', 366], ['1900-02-28', 1], ['2024-01-01', 100000]]) run('addDays', [d, n], P.addDays);
const raws = [{}, null, 5, 'x', [], { supplier: ' Acme\u0001 Ltd ', partNo: 'A-1', price: '1 234,50', currency: 'eur', leadDays: '2 weeks', link: 'https://x.example/p?a=1', quoted: '2024-05-01', note: 'n' },
  { price: 'free', leadDays: 'soon', currency: 'EURO', link: 'ftp://x', quoted: '2024-13-01', ordered: '2024-1-1', due: 'x', received: 'y' },
  { ordered: '2024-05-10', due: '2024-05-01' }, { ordered: '2024-05-10', due: '2024-05-10', orderNo: 'PO-1', received: '2024-05-20' },
  { link: 'HTTP://UP.example/A', currency: 'usd', price: 12, leadDays: 14, quoted: '2024-02-31' }, { link: 'https://a b', price: '-3' }, { link: 'https://' }, { link: 'http://x/<y>' },
  { supplier: 'x'.repeat(200), note: 'n'.repeat(400), partNo: 'p'.repeat(100), price: '1'.repeat(40) }, { price: '1'.repeat(30), leadDays: '9'.repeat(10) }, { price: null, supplier: 0, note: false, partNo: true }, { currency: 'ab', ordered: '2024-05-10' },
  { supplier: '  ', price: '  ', orderNo: ' PO ' }, { leadDays: '1\n2', price: '1\t5' }];
for (const r of raws) run('cleanPurchase', [r], P.cleanPurchase);
for (const r of raws) { const p = P.cleanPurchase(r).purchase; run('isEmpty', [p], P.isEmpty); run('purchaseRows', [p], P.purchaseRows); run('toSourceAttrs', [p], P.toSourceAttrs); }
run('isEmpty', [null], P.isEmpty); run('isEmpty', [{ supplier: '' }], P.isEmpty); run('purchaseRows', [null], P.purchaseRows); run('toSourceAttrs', [null], P.toSourceAttrs);
const props = [null, {}, { Supplier: 'S', UnitPrice: '12.50', Currency: 'EUR', LeadTimeDays: '14', ProductLink: 'https://a.b/c' }, { UnitPrice: 'junk', Supplier: '' }, { OrderNumber: 'PO1', OrderDate: '2024-01-02', DueDate: '2024-01-09', Note: null }, { unitprice: '5' }, { Supplier: 5, PartNumber: 12 }, 'str', 7];
for (const p of props) run('readPurchase', [p], P.readPurchase);
const attrs = [null, {}, 5, [], { 'CC-PURCHASE-SUPPLIER': 'Own', 'CC-PURCHASE-UNITPRICE': '10.00', 'CC-PURCHASE-CURRENCY': 'GBP', 'CC-PURCHASE-PARTNUMBER': 'X1' },
  { Price: '120 EUR', Vendor: 'V', SKU: 's-1', URL: 'https://m.example/' }, { Price: '€120' }, { Price: '£99.5' }, { Price: 'USD 40', Currency: '' }, { 'Pset.Cost': '12', 'Other.LeadTime': '3 wk', Delivery: '9' },
  { 'CC-PURCHASE-UNITPRICE': 'bad', Price: '5' }, { Price: 'bad', Supplier: 'ok' }, { 'CC-FOO': 'x', 'CC-PURCHASE-SUPPLIER': '' , Supplier: 'fallback' }, { 'Part Number': 'PN-9', 'Article_Number': 'A9' }, { Article_Number: 'A9', 'Part Number': 'PN-9' },
  { 'Manufacturer.Supplier': 'M', 'CobieSupplier': 'c' }, { 'Item-Number.Supplier': 'z' }, { price: '1', PRICE: '2' }, { Price: 'EURO 5' }, { Price: 'AB 5' }, { Price: 'xEUR 5 USD' }, { Price: 'ABCD EUR 5' }, { 'CC-PURCHASE-ORDERNUMBER': 'PO', 'CC-PURCHASE-NOTE': 'n', 'CC-PURCHASE-PRODUCTLINK': 'https://q.q/' }, { Price: null, Supplier: null }, { Price: 0 }, { Price: 12.5, 'Lead Time': 14 }, { '1': 'a', Supplier: 'S', '0': 'b' }];
for (const a of attrs) run('fromSourceAttrs', [a], P.fromSourceAttrs);
// the list: the words come back as key + JSON of the parameters; money is the default or a custom one
const T = (k, p) => k + (p ? JSON.stringify(p) : '');
const listOf = (entries, o = {}) => { const opts = { t: T }; if (o.money === 'custom') opts.money = (n, c) => '[' + c + ' ' + n + ']'; if (o.today !== undefined) opts.today = o.today; if (o.show !== undefined) opts.show = o.show; return P.purchaseList(entries, opts); };
const E = (name, maker, model, q, purchase, extra = {}) => ({ ids: [name + q], name, maker, model, quantity: q, purchase, ...extra });
const A = { partNo: 'A1', supplier: 'S', price: '10.00', currency: 'EUR', leadDays: '14' };
const entries1 = [E('Door', 'M1', 'D1', 2, A), E('Door', 'M1', 'D1', 3, A), E('Chair', 'M2', 'C1', 1, { price: '49.90', currency: 'USD', leadDays: '30' }), E('Lamp', '', '', 4, {}), E('Arm', 'x', 'y', 2, { price: '5.5', currency: 'EUR' }),
  E('Table', 'T', 'T1', 1, { price: '300', currency: '' }), E('Bench', 'B', 'B1', 0, { price: '20', currency: 'EUR' }), E('Bench', 'B', 'B1', -2, { price: '20', currency: 'EUR' }), E('Bench', 'B', 'B1', 'x', { price: '20', currency: 'EUR' })];
const ord = (o) => ({ ...A, ...o });
const entries2 = [E('Win', 'W', 'W1', 2, ord({ ordered: '2024-05-01', due: '2024-06-01', orderNo: 'PO-1' })), E('Win', 'W', 'W1', 1, ord({ ordered: '2024-05-01', due: '2024-05-20', orderNo: 'PO-2' })), E('Win', 'W', 'W1', 1, ord({ ordered: '2024-05-03', due: '2024-05-25', received: '2024-05-22', orderNo: 'PO-1' })),
  E('Slab', 'S', 'S1', 3, ord({ ordered: '2024-04-01', due: '2024-04-20', received: '2024-04-18' })), E('Slab', 'S', 'S1', 0, ord({})), E('Brick', 'B', 'K', 5, ord({ received: '2024-03-01' })), E('Brick', 'B', 'K', 5, ord({ ordered: '2024-03-01' })),
  E('Pipe', 'P', 'P1', 7, ord({ ordered: '2024-07-01', due: '2024-08-01' })), E('Fam', 'F', 'F1', 2, { price: '8', currency: 'EUR' }, { kind: 'family' }), E('Gen', 'G', 'G1', 2, { price: '9' }, { kind: 'generic' }), E('Plain', 'P', 'Q', 1, null), E('Plain2', 'P', 'Q', 1, undefined)];
for (const o of [{}, { money: 'custom' }, { today: '2024-06-15' }, { today: '2024-05-21', money: 'custom' }, { today: '2024-09-01', show: 'late' }, { show: 'toorder' }, { show: 'onorder', today: '2024-06-15' }, { show: 'received' }, { show: 'all' }, { show: 'zzz' }]) {
  run('purchaseList', [entries1, o], listOf); run('purchaseList', [entries2, o], listOf);
}
run('purchaseList', [[], {}], listOf); run('purchaseList', [null, {}], listOf); run('purchaseList', [[{}], {}], listOf); run('purchaseList', [[{ ids: [1, 2], name: 'N', purchase: { price: 'abc', leadDays: 'soon' } }], {}], listOf);
run('purchaseList', [[E('Z', 'm', 'x', 1, { price: '1.005', currency: 'JPY' }), E('Z', 'm', 'x', 3, { price: '1.005', currency: 'JPY' }), E('A', 'm', 'x', 3, { price: '0.1', currency: 'CHF' }), E('b', 'm', 'x', 3, { price: '0.2', currency: 'CHF' }), E('é', 'm', 'x', 1, {})], { money: 'custom' }], listOf);
const L = (o) => ({ late: false, orderedQty: 0, receivedQty: 0, qty: 5, ...o });
for (const show of [undefined, null, '', 'all', 'late', 'toorder', 'received', 'onorder', 'x']) for (const l of [L({}), L({ late: true }), L({ orderedQty: 5 }), L({ orderedQty: 5, receivedQty: 2 }), L({ receivedQty: 1, orderedQty: 1 })]) run('lineMatches', [l, show], P.lineMatches);
save('fp22_b2_purchase_oracle.json');
