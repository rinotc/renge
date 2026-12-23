export function linkedOption(field) {
  return ["linked:" + field.key, field.label];
}

export function newField(value, catalog) {
  const linked = catalog.find(field => linkedOption(field)[0] === value);
  if (linked) return structuredClone(linked);
  return {label: "", kind: value, options: [], values: []};
}
