import {test} from "node:test";
import assert from "node:assert/strict";
import {linkedOption, newField} from "../resources/field-options.mjs";

test("自由な時間項目と開始時刻を同じ行事に追加できる", () => {
  const start = {key:"time", kind:"time", label:"開始時刻", values:[], options:[]};
  const free = newField("time", [start]);
  const linked = newField(linkedOption(start)[0], [start]);
  assert.equal(free.kind, "time");
  assert.equal(free.key, undefined);
  assert.deepEqual(linked, start);
  linked.values.push("09:00");
  assert.deepEqual(start.values, []);
  assert.deepEqual(free.values, []);
});
