/**
 * Lightweight, zero-network Zod v3/v4 compatible schema runtime exposed as `window.z`
 * inside `elaina-sandbox`. Modern MVU Zod frontend cards (e.g. Vue3 + Pinia + Zod v4
 * status/opening panels) expect `window.z` (and `z.z` self-reference) to be globally
 * available just like in SillyTavern's JS-Slash-Runner / Tavern Helper environment.
 */

type ParseResult<T = unknown> =
  | { success: true; data: T }
  | { success: false; error: { issues: Array<{ path: Array<string | number>; message: string }> } };

export interface ZodLikeSchema<T = unknown> {
  _kind: string;
  _parser?: (input: unknown, schema: ZodLikeSchema<never>) => unknown;
  _shape?: Record<string, ZodLikeSchema>;
  _inner?: ZodLikeSchema;
  _valueSchema?: ZodLikeSchema;
  _defaultFn?: () => unknown;
  _prefaultFn?: () => unknown;
  _catchFn?: (ctx: { input: unknown }) => unknown;
  _transforms: Array<(val: unknown) => unknown>;
  _description?: string;
  parse(input: unknown): T;
  safeParse(input: unknown): ParseResult<T>;
  default(val: unknown): ZodLikeSchema<T>;
  prefault(val: unknown): ZodLikeSchema<T>;
  optional(): ZodLikeSchema<T | undefined>;
  nullable(): ZodLikeSchema<T | null>;
  nullish(): ZodLikeSchema<T | null | undefined>;
  catch(val: unknown): ZodLikeSchema<T>;
  describe(text: string): ZodLikeSchema<T>;
  transform<U = unknown>(fn: (val: T) => U): ZodLikeSchema<U>;
  refine(fn: (val: T) => boolean, _msg?: unknown): ZodLikeSchema<T>;
  superRefine(_fn: unknown): ZodLikeSchema<T>;
  pipe(next: ZodLikeSchema): ZodLikeSchema;
  min(_n: number, _msg?: unknown): ZodLikeSchema<T>;
  max(_n: number, _msg?: unknown): ZodLikeSchema<T>;
  int(_msg?: unknown): ZodLikeSchema<T>;
  finite(_msg?: unknown): ZodLikeSchema<T>;
  positive(_msg?: unknown): ZodLikeSchema<T>;
  nonnegative(_msg?: unknown): ZodLikeSchema<T>;
  nonempty(_msg?: unknown): ZodLikeSchema<T>;
  trim(): ZodLikeSchema<T>;
  passthrough(): ZodLikeSchema<T>;
  strict(): ZodLikeSchema<T>;
  strip(): ZodLikeSchema<T>;
  partial(): ZodLikeSchema<T>;
  extend(extra: Record<string, ZodLikeSchema>): ZodLikeSchema<T>;
  merge(other: ZodLikeSchema): ZodLikeSchema<T>;
  pick(mask: Record<string, boolean>): ZodLikeSchema<T>;
  omit(mask: Record<string, boolean>): ZodLikeSchema<T>;
  readonly shape?: Record<string, ZodLikeSchema>;
}

function cloneDefault(val: unknown): unknown {
  if (typeof val === "function") {
    try {
      return (val as () => unknown)();
    } catch {
      return undefined;
    }
  }
  if (val && typeof val === "object") {
    try {
      return JSON.parse(JSON.stringify(val));
    } catch {
      return Array.isArray(val) ? [...val] : { ...(val as Record<string, unknown>) };
    }
  }
  return val;
}

function makeSchema<T = unknown>(
  kind: string,
  parser: (input: unknown, schema: ZodLikeSchema<T>) => unknown,
  extra?: Partial<ZodLikeSchema<T>>,
): ZodLikeSchema<T> {
  const schema: ZodLikeSchema<T> = {
    _kind: kind,
    _parser: parser as (input: unknown, schema: ZodLikeSchema<never>) => unknown,
    _transforms: [],
    ...extra,
    parse(input: unknown): T {
      let current = input;
      if (current === undefined) {
        if (schema._defaultFn) {
          return applyTransforms(schema._defaultFn(), schema._transforms) as T;
        }
        if (schema._prefaultFn) {
          current = schema._prefaultFn();
        }
      }
      try {
        const parsed = parser(current, schema);
        return applyTransforms(parsed, schema._transforms) as T;
      } catch (err) {
        if (schema._catchFn) {
          return schema._catchFn({ input }) as T;
        }
        throw err;
      }
    },
    safeParse(input: unknown): ParseResult<T> {
      try {
        return { success: true, data: schema.parse(input) };
      } catch (err) {
        return {
          success: false,
          error: {
            issues: [{ path: [], message: err instanceof Error ? err.message : String(err) }],
          },
        };
      }
    },
    default(val: unknown) {
      return cloneWith(schema, { _defaultFn: () => cloneDefault(val) });
    },
    prefault(val: unknown) {
      return cloneWith(schema, { _prefaultFn: () => cloneDefault(val) });
    },
    optional() {
      return makeSchema("optional", (v) => (v === undefined ? undefined : schema.parse(v)), {
        _inner: schema,
      }) as ZodLikeSchema<T | undefined>;
    },
    nullable() {
      return makeSchema("nullable", (v) => (v === null ? null : schema.parse(v)), {
        _inner: schema,
      }) as ZodLikeSchema<T | null>;
    },
    nullish() {
      return makeSchema("nullish", (v) => (v == null ? v : schema.parse(v)), {
        _inner: schema,
      }) as ZodLikeSchema<T | null | undefined>;
    },
    catch(val: unknown) {
      return cloneWith(schema, {
        _catchFn:
          typeof val === "function"
            ? (val as (ctx: { input: unknown }) => unknown)
            : () => cloneDefault(val),
      });
    },
    describe(text: string) {
      return cloneWith(schema, { _description: text });
    },
    transform<U = unknown>(fn: (val: T) => U) {
      return cloneWith(schema, {
        _transforms: [...schema._transforms, fn as (val: unknown) => unknown],
      }) as unknown as ZodLikeSchema<U>;
    },
    refine() {
      return schema;
    },
    superRefine() {
      return schema;
    },
    pipe(next: ZodLikeSchema) {
      return makeSchema("pipe", (v) => next.parse(schema.parse(v)));
    },
    min() {
      return schema;
    },
    max() {
      return schema;
    },
    int() {
      return schema;
    },
    finite() {
      return schema;
    },
    positive() {
      return schema;
    },
    nonnegative() {
      return schema;
    },
    nonempty() {
      return schema;
    },
    trim() {
      return cloneWith(schema, {
        _transforms: [
          ...schema._transforms,
          (v) => (typeof v === "string" ? v.trim() : v),
        ],
      });
    },
    passthrough() {
      return schema;
    },
    strict() {
      return schema;
    },
    strip() {
      return schema;
    },
    partial() {
      if (!schema._shape) return schema;
      const nextShape: Record<string, ZodLikeSchema> = {};
      for (const [k, s] of Object.entries(schema._shape)) {
        nextShape[k] = s.optional();
      }
      return buildObjectSchema(nextShape) as ZodLikeSchema<T>;
    },
    extend(extraShape: Record<string, ZodLikeSchema>) {
      return buildObjectSchema({ ...(schema._shape ?? {}), ...extraShape }) as ZodLikeSchema<T>;
    },
    merge(other: ZodLikeSchema) {
      return buildObjectSchema({
        ...(schema._shape ?? {}),
        ...(other?._shape ?? {}),
      }) as ZodLikeSchema<T>;
    },
    pick(mask: Record<string, boolean>) {
      const nextShape: Record<string, ZodLikeSchema> = {};
      for (const [k, s] of Object.entries(schema._shape ?? {})) {
        if (mask[k]) nextShape[k] = s;
      }
      return buildObjectSchema(nextShape) as ZodLikeSchema<T>;
    },
    omit(mask: Record<string, boolean>) {
      const nextShape: Record<string, ZodLikeSchema> = {};
      for (const [k, s] of Object.entries(schema._shape ?? {})) {
        if (!mask[k]) nextShape[k] = s;
      }
      return buildObjectSchema(nextShape) as ZodLikeSchema<T>;
    },
  };

  if (extra?._shape) {
    Object.defineProperty(schema, "shape", {
      get: () => schema._shape,
      enumerable: true,
    });
  }
  return schema;
}

function applyTransforms(val: unknown, transforms: Array<(v: unknown) => unknown>): unknown {
  let out = val;
  for (const fn of transforms) {
    out = fn(out);
  }
  return out;
}

function cloneWith<T>(
  base: ZodLikeSchema<T>,
  patch: Partial<ZodLikeSchema<T>>,
): ZodLikeSchema<T> {
  const mergedExtra: Partial<ZodLikeSchema<T>> = {
    _shape: base._shape,
    _inner: base._inner,
    _valueSchema: base._valueSchema,
    _defaultFn: base._defaultFn,
    _prefaultFn: base._prefaultFn,
    _catchFn: base._catchFn,
    _description: base._description,
    ...patch,
    _transforms: patch._transforms ?? [...base._transforms],
  };
  return makeSchema<T>(
    base._kind,
    base._parser as (input: unknown, schema: ZodLikeSchema<T>) => unknown,
    mergedExtra,
  );
}

function buildObjectSchema(shape: Record<string, ZodLikeSchema>): ZodLikeSchema<Record<string, unknown>> {
  return makeSchema<Record<string, unknown>>(
    "object",
    (input) => {
      const src =
        input && typeof input === "object" && !Array.isArray(input)
          ? (input as Record<string, unknown>)
          : {};
      const out: Record<string, unknown> = { ...src };
      for (const [key, fieldSchema] of Object.entries(shape)) {
        if (fieldSchema && typeof fieldSchema.parse === "function") {
          const parsed = fieldSchema.safeParse(src[key]);
          if (parsed.success) {
            if (parsed.data !== undefined || key in src) {
              out[key] = parsed.data;
            }
          } else if (key in src) {
            out[key] = src[key];
          }
        }
      }
      return out;
    },
    { _shape: shape },
  );
}

export function createZodShim(): Record<string, unknown> {
  const stringSchema = (coerce = false) =>
    makeSchema<string>("string", (v) => {
      if (typeof v === "string") return v;
      if (coerce && v != null) return String(v);
      if (v == null) return "";
      return String(v);
    });

  const numberSchema = (coerce = false) =>
    makeSchema<number>("number", (v) => {
      if (typeof v === "number" && Number.isFinite(v)) return v;
      if (coerce || typeof v === "string") {
        const n = Number(v);
        if (Number.isFinite(n)) return n;
      }
      return 0;
    });

  const booleanSchema = (coerce = false) =>
    makeSchema<boolean>("boolean", (v) => {
      if (typeof v === "boolean") return v;
      if (coerce) {
        if (typeof v === "string") {
          const l = v.trim().toLowerCase();
          if (l === "false" || l === "0" || l === "") return false;
          return true;
        }
        return Boolean(v);
      }
      return Boolean(v);
    });

  const arraySchema = (itemSchema?: ZodLikeSchema) =>
    makeSchema<unknown[]>("array", (v) => {
      if (!Array.isArray(v)) return [];
      if (!itemSchema) return [...v];
      return v.map((item) => {
        const res = itemSchema.safeParse(item);
        return res.success ? res.data : item;
      });
    });

  const recordSchema = (arg1?: ZodLikeSchema, arg2?: ZodLikeSchema) => {
    const valSchema = arg2 ?? arg1;
    return makeSchema<Record<string, unknown>>(
      "record",
      (v) => {
        if (!v || typeof v !== "object" || Array.isArray(v)) return {};
        const out: Record<string, unknown> = {};
        for (const [k, item] of Object.entries(v as Record<string, unknown>)) {
          if (k.startsWith("$")) continue;
          if (valSchema && typeof valSchema.safeParse === "function") {
            const res = valSchema.safeParse(item);
            out[k] = res.success ? res.data : item;
          } else {
            out[k] = item;
          }
        }
        return out;
      },
      { _valueSchema: valSchema },
    );
  };

  const enumSchema = (values: readonly string[] | Record<string, string>) => {
    const allowed = Array.isArray(values) ? values : Object.values(values ?? {});
    return makeSchema<string>("enum", (v) => {
      const s = typeof v === "string" ? v : String(v ?? "");
      if (allowed.includes(s)) return s;
      return allowed[0] ?? s;
    });
  };

  const unionSchema = (options: ZodLikeSchema[]) =>
    makeSchema("union", (v) => {
      for (const opt of options ?? []) {
        const res = opt?.safeParse?.(v);
        if (res?.success) return res.data;
      }
      return v;
    });

  const literalSchema = (lit: unknown) => makeSchema("literal", (v) => (v === lit ? v : lit));
  const anySchema = () => makeSchema("any", (v) => v);
  const tupleSchema = (items: ZodLikeSchema[]) =>
    makeSchema<unknown[]>("tuple", (v) => {
      const arr = Array.isArray(v) ? v : [];
      return (items ?? []).map((s, i) => {
        const res = s?.safeParse?.(arr[i]);
        return res?.success ? res.data : arr[i];
      });
    });

  const zObj: Record<string, unknown> = {
    object: (shape: Record<string, ZodLikeSchema> = {}) => buildObjectSchema(shape),
    looseObject: (shape: Record<string, ZodLikeSchema> = {}) => buildObjectSchema(shape),
    strictObject: (shape: Record<string, ZodLikeSchema> = {}) => buildObjectSchema(shape),
    string: () => stringSchema(false),
    number: () => numberSchema(false),
    boolean: () => booleanSchema(false),
    array: (item?: ZodLikeSchema) => arraySchema(item),
    record: (a?: ZodLikeSchema, b?: ZodLikeSchema) => recordSchema(a, b),
    enum: (vals: readonly string[] | Record<string, string>) => enumSchema(vals),
    nativeEnum: (vals: Record<string, string>) => enumSchema(vals),
    union: (opts: ZodLikeSchema[]) => unionSchema(opts),
    discriminatedUnion: (_key: string, opts: ZodLikeSchema[]) => unionSchema(opts),
    literal: (val: unknown) => literalSchema(val),
    tuple: (items: ZodLikeSchema[]) => tupleSchema(items),
    any: () => anySchema(),
    unknown: () => anySchema(),
    null: () => makeSchema("null", () => null),
    undefined: () => makeSchema("undefined", () => undefined),
    void: () => makeSchema("void", () => undefined),
    date: () => makeSchema("date", (v) => (v instanceof Date ? v : new Date(String(v ?? "")))),
    preprocess: (fn: (v: unknown) => unknown, next: ZodLikeSchema) =>
      makeSchema("preprocess", (v) => next.parse(fn(v))),
    custom: () => anySchema(),
    coerce: {
      string: () => stringSchema(true),
      number: () => numberSchema(true),
      boolean: () => booleanSchema(true),
      date: () => makeSchema("date", (v) => (v instanceof Date ? v : new Date(String(v ?? "")))),
    },
  };
  // Zod v4 exposes self-referential `z.z`
  zObj.z = zObj;
  return zObj;
}
