/**
 * Lightweight, zero-network Zod v3/v4 compatible schema runtime exposed as `window.z`
 * inside `elaina-sandbox`. Modern MVU Zod frontend cards (e.g. Vue3 + Pinia + Zod v4
 * status/opening panels & `registerMvuSchema`) expect `window.z` (and `z.z` self-reference)
 * to support real validation, `.prefault()`, `.default()`, `.catch()`, `.transform()`,
 * `.min/.max/.int/.regex/.length`, `z.union` / `z.discriminatedUnion`, `z.ZodObject`,
 * `z.partialRecord`, `z.templateLiteral`, `z.NEVER`, and `z.prettifyError`.
 */

export interface ZodIssue {
  code?: string;
  path: Array<string | number>;
  message: string;
}

export class ZodError extends Error {
  readonly issues: ZodIssue[];
  constructor(issues: ZodIssue[]) {
    super(
      issues
        .map((i) => `${i.path.length > 0 ? `${i.path.join(".")}: ` : ""}${i.message}`)
        .join("; ") || "Zod validation failed",
    );
    this.name = "ZodError";
    this.issues = issues;
  }
}

type ParseResult<T = unknown> =
  | { success: true; data: T }
  | { success: false; error: ZodError };

export const ZOD_NEVER: unique symbol = Symbol("zod_never");

export interface ZodLikeSchema<T = unknown> {
  _kind: string;
  _shape?: Record<string, ZodLikeSchema>;
  _inner?: ZodLikeSchema;
  _valueSchema?: ZodLikeSchema;
  _minNum?: number;
  _maxNum?: number;
  _hasCatch?: boolean;
  _description?: string;
  _meta?: Record<string, unknown>;
  parse(input: unknown): T;
  safeParse(input: unknown): ParseResult<T>;
  parseAsync(input: unknown): Promise<T>;
  safeParseAsync(input: unknown): Promise<ParseResult<T>>;
  default(val: unknown): ZodLikeSchema<T>;
  prefault(val: unknown): ZodLikeSchema<T>;
  optional(): ZodLikeSchema<T | undefined>;
  nullable(): ZodLikeSchema<T | null>;
  nullish(): ZodLikeSchema<T | null | undefined>;
  catch(val: unknown): ZodLikeSchema<T>;
  describe(text: string): ZodLikeSchema<T>;
  meta(info: Record<string, unknown>): ZodLikeSchema<T>;
  readonly(): ZodLikeSchema<T>;
  unwrap(): ZodLikeSchema;
  transform<U = unknown>(fn: (val: T, ctx: { addIssue: (issue: Partial<ZodIssue>) => void }) => U): ZodLikeSchema<U>;
  refine(fn: (val: T) => boolean, msg?: unknown): ZodLikeSchema<T>;
  superRefine(fn: (val: T, ctx: { addIssue: (issue: Partial<ZodIssue>) => void }) => void): ZodLikeSchema<T>;
  pipe(next: ZodLikeSchema): ZodLikeSchema;
  min(n: number, msg?: unknown): ZodLikeSchema<T>;
  max(n: number, msg?: unknown): ZodLikeSchema<T>;
  gte(n: number, msg?: unknown): ZodLikeSchema<T>;
  lte(n: number, msg?: unknown): ZodLikeSchema<T>;
  gt(n: number, msg?: unknown): ZodLikeSchema<T>;
  lt(n: number, msg?: unknown): ZodLikeSchema<T>;
  length(n: number, msg?: unknown): ZodLikeSchema<T>;
  regex(re: RegExp, msg?: unknown): ZodLikeSchema<T>;
  int(msg?: unknown): ZodLikeSchema<T>;
  finite(msg?: unknown): ZodLikeSchema<T>;
  positive(msg?: unknown): ZodLikeSchema<T>;
  nonnegative(msg?: unknown): ZodLikeSchema<T>;
  nonempty(msg?: unknown): ZodLikeSchema<T>;
  trim(): ZodLikeSchema<T>;
  toLowerCase(): ZodLikeSchema<T>;
  toUpperCase(): ZodLikeSchema<T>;
  passthrough(): ZodLikeSchema<T>;
  strict(): ZodLikeSchema<T>;
  strip(): ZodLikeSchema<T>;
  partial(): ZodLikeSchema<T>;
  deepPartial(): ZodLikeSchema<T>;
  extend(extra: Record<string, ZodLikeSchema>): ZodLikeSchema<T>;
  merge(other: ZodLikeSchema): ZodLikeSchema<T>;
  pick(mask: Record<string, boolean>): ZodLikeSchema<T>;
  omit(mask: Record<string, boolean>): ZodLikeSchema<T>;
  keyof(): ZodLikeSchema<string>;
  readonly shape?: Record<string, ZodLikeSchema>;
  readonly def?: { type: string; shape?: Record<string, ZodLikeSchema>; innerType?: ZodLikeSchema };
}

export class ZodType {}
export class ZodObject extends ZodType {}

function extractMessage(msg: unknown, fallback: string): string {
  if (typeof msg === "string" && msg.trim()) return msg;
  if (msg && typeof msg === "object") {
    const m = (msg as { message?: unknown; error?: unknown }).message ?? (msg as { error?: unknown }).error;
    if (typeof m === "string" && m.trim()) return m;
  }
  return fallback;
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

function toZodError(err: unknown, pathPrefix: Array<string | number> = []): ZodError {
  if (err instanceof ZodError) {
    if (pathPrefix.length === 0) return err;
    return new ZodError(
      err.issues.map((i) => ({ ...i, path: [...pathPrefix, ...i.path] })),
    );
  }
  return new ZodError([
    {
      path: pathPrefix,
      message: err instanceof Error ? err.message : String(err),
    },
  ]);
}

function prettifyError(error: unknown): string {
  const issues: ZodIssue[] =
    error && typeof error === "object" && Array.isArray((error as { issues?: unknown }).issues)
      ? ((error as { issues: ZodIssue[] }).issues)
      : [{ path: [], message: error instanceof Error ? error.message : String(error ?? "Validation error") }];
  return issues
    .map((issue) => {
      const pathStr = issue.path && issue.path.length > 0 ? `  → at ${issue.path.join(".")}` : "";
      return `✖ ${issue.message}${pathStr ? `\n${pathStr}` : ""}`;
    })
    .join("\n");
}

function propagateBounds<T>(
  base: ZodLikeSchema<unknown>,
  extra?: Partial<ZodLikeSchema<T>>,
): Partial<ZodLikeSchema<T>> {
  return {
    _minNum: base._minNum,
    _maxNum: base._maxNum,
    _hasCatch: base._hasCatch,
    _shape: base._shape,
    _inner: base as ZodLikeSchema,
    ...extra,
  };
}

function makeSchema<T = unknown>(
  kind: string,
  parser: (input: unknown, schema: ZodLikeSchema<T>) => unknown,
  extra?: Partial<ZodLikeSchema<T>>,
  proto?: object,
): ZodLikeSchema<T> {
  const schema: ZodLikeSchema<T> = Object.create(proto ?? ZodType.prototype);
  Object.assign(schema, {
    _kind: kind,
    ...extra,
    parse(input: unknown): T {
      const result = parser(input, schema);
      if (result === ZOD_NEVER) {
        throw new ZodError([{ code: "custom", path: [], message: "Invalid value (z.NEVER)" }]);
      }
      return result as T;
    },
    safeParse(input: unknown): ParseResult<T> {
      try {
        return { success: true, data: schema.parse(input) };
      } catch (err) {
        return { success: false, error: toZodError(err) };
      }
    },
    async parseAsync(input: unknown): Promise<T> {
      return schema.parse(input);
    },
    async safeParseAsync(input: unknown): Promise<ParseResult<T>> {
      return schema.safeParse(input);
    },
    default(val: unknown) {
      return makeSchema<T>(
        "default",
        (v) => (v === undefined ? cloneDefault(val) : schema.parse(v)),
        propagateBounds<T>(schema),
      );
    },
    prefault(val: unknown) {
      return makeSchema<T>(
        "prefault",
        (v) => schema.parse(v === undefined ? cloneDefault(val) : v),
        propagateBounds<T>(schema),
      );
    },
    optional() {
      return makeSchema<T | undefined>(
        "optional",
        (v) => (v === undefined ? undefined : schema.parse(v)),
        propagateBounds<T | undefined>(schema),
      );
    },
    nullable() {
      return makeSchema<T | null>(
        "nullable",
        (v) => (v === null ? null : schema.parse(v)),
        propagateBounds<T | null>(schema),
      );
    },
    nullish() {
      return makeSchema<T | null | undefined>(
        "nullish",
        (v) => (v == null ? v : schema.parse(v)),
        propagateBounds<T | null | undefined>(schema),
      );
    },
    catch(val: unknown) {
      return makeSchema<T>(
        "catch",
        (v) => {
          try {
            return schema.parse(v);
          } catch (err) {
            const zErr = toZodError(err);
            return typeof val === "function"
              ? (val as (ctx: { input: unknown; error: ZodError }) => unknown)({
                  input: v,
                  error: zErr,
                })
              : cloneDefault(val);
          }
        },
        propagateBounds<T>(schema, { _hasCatch: true }),
      );
    },
    describe(text: string) {
      return makeSchema<T>(
        schema._kind,
        (v) => schema.parse(v),
        propagateBounds<T>(schema, { _description: text }),
        Object.getPrototypeOf(schema),
      );
    },
    meta(info: Record<string, unknown>) {
      return makeSchema<T>(
        schema._kind,
        (v) => schema.parse(v),
        propagateBounds<T>(schema, { _meta: { ...(schema._meta ?? {}), ...(info ?? {}) } }),
        Object.getPrototypeOf(schema),
      );
    },
    readonly() {
      return makeSchema<T>(
        "readonly",
        (v) => schema.parse(v),
        propagateBounds<T>(schema),
      );
    },
    unwrap() {
      return schema._inner ?? schema;
    },
    transform<U = unknown>(
      fn: (val: T, ctx: { addIssue: (issue: Partial<ZodIssue>) => void }) => U,
    ) {
      return makeSchema<U>(
        "transform",
        (v) => {
          const parsed = schema.parse(v);
          const issues: ZodIssue[] = [];
          const out = fn(parsed, {
            addIssue(issue) {
              issues.push({
                code: issue.code ?? "custom",
                path: issue.path ?? [],
                message: issue.message ?? "Transform validation failed",
              });
            },
          });
          if (issues.length > 0) throw new ZodError(issues);
          if (out === ZOD_NEVER) {
            throw new ZodError([{ code: "custom", path: [], message: "Transform aborted with z.NEVER" }]);
          }
          return out;
        },
        { _inner: schema },
      );
    },
    refine(fn: (val: T) => boolean, msg?: unknown) {
      return makeSchema<T>(
        "refine",
        (v) => {
          const parsed = schema.parse(v);
          if (!fn(parsed)) {
            throw new ZodError([
              { code: "custom", path: [], message: extractMessage(msg, "Invalid value") },
            ]);
          }
          return parsed;
        },
        propagateBounds<T>(schema),
      );
    },
    superRefine(fn: (val: T, ctx: { addIssue: (issue: Partial<ZodIssue>) => void }) => void) {
      return makeSchema<T>(
        "superRefine",
        (v) => {
          const parsed = schema.parse(v);
          const issues: ZodIssue[] = [];
          fn(parsed, {
            addIssue(issue) {
              issues.push({
                code: issue.code ?? "custom",
                path: issue.path ?? [],
                message: issue.message ?? "Invalid value",
              });
            },
          });
          if (issues.length > 0) throw new ZodError(issues);
          return parsed;
        },
        propagateBounds<T>(schema),
      );
    },
    pipe(next: ZodLikeSchema) {
      return makeSchema("pipe", (v) => next.parse(schema.parse(v)), {
        _inner: next,
        _minNum: next._minNum ?? schema._minNum,
        _maxNum: next._maxNum ?? schema._maxNum,
        _shape: next._shape,
      });
    },
    min(n: number, msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => {
          const parsed = schema.parse(v);
          if (typeof parsed === "number" && parsed < n) {
            throw new ZodError([
              { code: "too_small", path: [], message: extractMessage(msg, `Number must be >= ${n}`) },
            ]);
          }
          if ((typeof parsed === "string" || Array.isArray(parsed)) && parsed.length < n) {
            throw new ZodError([
              { code: "too_small", path: [], message: extractMessage(msg, `Length must be >= ${n}`) },
            ]);
          }
          return parsed;
        },
        propagateBounds<T>(schema, {
          _minNum: schema._minNum !== undefined ? Math.max(schema._minNum, n) : n,
        }),
      );
    },
    max(n: number, msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => {
          const parsed = schema.parse(v);
          if (typeof parsed === "number" && parsed > n) {
            throw new ZodError([
              { code: "too_big", path: [], message: extractMessage(msg, `Number must be <= ${n}`) },
            ]);
          }
          if ((typeof parsed === "string" || Array.isArray(parsed)) && parsed.length > n) {
            throw new ZodError([
              { code: "too_big", path: [], message: extractMessage(msg, `Length must be <= ${n}`) },
            ]);
          }
          return parsed;
        },
        propagateBounds<T>(schema, {
          _maxNum: schema._maxNum !== undefined ? Math.min(schema._maxNum, n) : n,
        }),
      );
    },
    gte(n: number, msg?: unknown) {
      return schema.min(n, msg);
    },
    lte(n: number, msg?: unknown) {
      return schema.max(n, msg);
    },
    gt(n: number, msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => {
          const parsed = schema.parse(v);
          if (typeof parsed === "number" && !(parsed > n)) {
            throw new ZodError([
              { code: "too_small", path: [], message: extractMessage(msg, `Number must be > ${n}`) },
            ]);
          }
          return parsed;
        },
        propagateBounds<T>(schema),
      );
    },
    lt(n: number, msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => {
          const parsed = schema.parse(v);
          if (typeof parsed === "number" && !(parsed < n)) {
            throw new ZodError([
              { code: "too_big", path: [], message: extractMessage(msg, `Number must be < ${n}`) },
            ]);
          }
          return parsed;
        },
        propagateBounds<T>(schema),
      );
    },
    length(n: number, msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => {
          const parsed = schema.parse(v);
          if ((typeof parsed === "string" || Array.isArray(parsed)) && parsed.length !== n) {
            throw new ZodError([
              { code: "custom", path: [], message: extractMessage(msg, `Length must be ${n}`) },
            ]);
          }
          return parsed;
        },
        propagateBounds<T>(schema),
      );
    },
    regex(re: RegExp, msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => {
          const parsed = schema.parse(v);
          if (typeof parsed === "string" && !re.test(parsed)) {
            throw new ZodError([
              { code: "invalid_string", path: [], message: extractMessage(msg, `String does not match ${re}`) },
            ]);
          }
          return parsed;
        },
        propagateBounds<T>(schema),
      );
    },
    int(msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => {
          const parsed = schema.parse(v);
          if (typeof parsed === "number" && !Number.isInteger(parsed)) {
            throw new ZodError([
              { code: "invalid_type", path: [], message: extractMessage(msg, "Expected integer") },
            ]);
          }
          return parsed;
        },
        propagateBounds<T>(schema),
      );
    },
    finite(msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => {
          const parsed = schema.parse(v);
          if (typeof parsed === "number" && !Number.isFinite(parsed)) {
            throw new ZodError([
              { code: "invalid_type", path: [], message: extractMessage(msg, "Expected finite number") },
            ]);
          }
          return parsed;
        },
        propagateBounds<T>(schema),
      );
    },
    positive(msg?: unknown) {
      return schema.gt(0, msg ?? "Number must be > 0");
    },
    nonnegative(msg?: unknown) {
      return schema.min(0, msg ?? "Number must be >= 0");
    },
    nonempty(msg?: unknown) {
      return schema.min(1, msg ?? "Must not be empty");
    },
    trim() {
      return makeSchema<T>(
        schema._kind,
        (v) => {
          const parsed = schema.parse(v);
          return typeof parsed === "string" ? parsed.trim() : parsed;
        },
        propagateBounds<T>(schema),
      );
    },
    toLowerCase() {
      return makeSchema<T>(
        schema._kind,
        (v) => {
          const parsed = schema.parse(v);
          return typeof parsed === "string" ? parsed.toLowerCase() : parsed;
        },
        propagateBounds<T>(schema),
      );
    },
    toUpperCase() {
      return makeSchema<T>(
        schema._kind,
        (v) => {
          const parsed = schema.parse(v);
          return typeof parsed === "string" ? parsed.toUpperCase() : parsed;
        },
        propagateBounds<T>(schema),
      );
    },
    passthrough() {
      if (!schema._shape) return schema;
      return buildObjectSchema(schema._shape, "passthrough") as ZodLikeSchema<T>;
    },
    strict() {
      if (!schema._shape) return schema;
      return buildObjectSchema(schema._shape, "strict") as ZodLikeSchema<T>;
    },
    strip() {
      if (!schema._shape) return schema;
      return buildObjectSchema(schema._shape, "strip") as ZodLikeSchema<T>;
    },
    partial() {
      if (!schema._shape) return schema;
      const nextShape: Record<string, ZodLikeSchema> = {};
      for (const [k, s] of Object.entries(schema._shape)) {
        nextShape[k] = s.optional();
      }
      return buildObjectSchema(nextShape) as ZodLikeSchema<T>;
    },
    deepPartial() {
      if (!schema._shape) return schema;
      const nextShape: Record<string, ZodLikeSchema> = {};
      for (const [k, s] of Object.entries(schema._shape)) {
        nextShape[k] = (s._shape ? s.deepPartial() : s).optional();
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
    keyof() {
      const keys = Object.keys(schema._shape ?? {});
      return makeSchema<string>("enum", (v) => {
        if (typeof v === "string" && keys.includes(v)) return v;
        throw new ZodError([{ code: "invalid_enum_value", path: [], message: `Expected one of ${keys.join(", ")}` }]);
      });
    },
  });

  if (extra?._shape) {
    Object.defineProperty(schema, "shape", {
      get: () => schema._shape,
      enumerable: true,
    });
  }
  Object.defineProperty(schema, "def", {
    get: () => ({
      type: schema._kind,
      shape: schema._shape,
      innerType: schema._inner,
    }),
    enumerable: false,
  });
  return schema;
}

function buildObjectSchema(
  shape: Record<string, ZodLikeSchema>,
  unknownKeys: "passthrough" | "strip" | "strict" = "passthrough",
): ZodLikeSchema<Record<string, unknown>> {
  return makeSchema<Record<string, unknown>>(
    "object",
    (input) => {
      if (!input || typeof input !== "object" || Array.isArray(input)) {
        throw new ZodError([{ code: "invalid_type", path: [], message: "Expected object" }]);
      }
      const src = input as Record<string, unknown>;
      const out: Record<string, unknown> = unknownKeys === "strip" ? {} : { ...src };
      const issues: ZodIssue[] = [];

      if (unknownKeys === "strict") {
        for (const k of Object.keys(src)) {
          if (!(k in shape)) {
            issues.push({
              code: "unrecognized_keys",
              path: [k],
              message: `Unrecognized key: ${k}`,
            });
          }
        }
      }

      for (const [key, fieldSchema] of Object.entries(shape)) {
        if (fieldSchema && typeof fieldSchema.safeParse === "function") {
          const parsed = fieldSchema.safeParse(src[key]);
          if (parsed.success) {
            if (parsed.data !== undefined || key in src) {
              out[key] = parsed.data;
            }
          } else {
            for (const issue of parsed.error.issues) {
              issues.push({ ...issue, path: [key, ...issue.path] });
            }
          }
        }
      }
      if (issues.length > 0) {
        throw new ZodError(issues);
      }
      return out;
    },
    { _shape: shape },
    ZodObject.prototype,
  );
}

function escapeRegexLiteral(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function templatePartToRegex(part: unknown): string {
  if (part === null || part === undefined) return "";
  if (typeof part === "string" || typeof part === "number" || typeof part === "boolean") {
    return escapeRegexLiteral(String(part));
  }
  if (typeof part === "object") {
    const s = part as ZodLikeSchema & { _values?: unknown[] };
    if (s._kind === "number" || s._kind === "int") return "-?\\d+(?:\\.\\d+)?";
    if (s._kind === "boolean") return "(?:true|false)";
    if (s._kind === "string") return ".*";
    if (Array.isArray(s._values) && s._values.length > 0) {
      return `(?:${s._values.map((v) => escapeRegexLiteral(String(v))).join("|")})`;
    }
  }
  return ".*";
}

export function createZodShim(): Record<string, unknown> {
  const stringSchema = (coerce = false) =>
    makeSchema<string>("string", (v) => {
      if (typeof v === "string") return v;
      if (coerce && v != null) return String(v);
      throw new ZodError([{ code: "invalid_type", path: [], message: "Expected string" }]);
    });

  const numberSchema = (coerce = false) =>
    makeSchema<number>("number", (v) => {
      if (typeof v === "number" && Number.isFinite(v)) return v;
      if (coerce && v !== undefined && v !== null && v !== "") {
        const n = Number(v);
        if (Number.isFinite(n)) return n;
      }
      throw new ZodError([{ code: "invalid_type", path: [], message: "Expected number" }]);
    });

  const booleanSchema = (coerce = false) =>
    makeSchema<boolean>("boolean", (v) => {
      if (typeof v === "boolean") return v;
      if (coerce) {
        if (typeof v === "string") {
          const l = v.trim().toLowerCase();
          if (l === "false" || l === "0" || l === "" || l === "no" || l === "off") return false;
          return true;
        }
        return Boolean(v);
      }
      throw new ZodError([{ code: "invalid_type", path: [], message: "Expected boolean" }]);
    });

  const arraySchema = (itemSchema?: ZodLikeSchema) =>
    makeSchema<unknown[]>("array", (v) => {
      if (!Array.isArray(v)) {
        throw new ZodError([{ code: "invalid_type", path: [], message: "Expected array" }]);
      }
      if (!itemSchema) return [...v];
      const out: unknown[] = [];
      const issues: ZodIssue[] = [];
      for (let i = 0; i < v.length; i++) {
        const res = itemSchema.safeParse(v[i]);
        if (res.success) {
          out.push(res.data);
        } else {
          for (const issue of res.error.issues) {
            issues.push({ ...issue, path: [i, ...issue.path] });
          }
        }
      }
      if (issues.length > 0) throw new ZodError(issues);
      return out;
    });

  const recordSchema = (
    arg1?: ZodLikeSchema,
    arg2?: ZodLikeSchema,
    partialValues = false,
  ) => {
    const keySchema = arg2 ? arg1 : undefined;
    const valSchema = arg2 ?? arg1;
    return makeSchema<Record<string, unknown>>(
      partialValues ? "partialRecord" : "record",
      (v) => {
        if (!v || typeof v !== "object" || Array.isArray(v)) {
          throw new ZodError([{ code: "invalid_type", path: [], message: "Expected record object" }]);
        }
        const out: Record<string, unknown> = {};
        const issues: ZodIssue[] = [];
        for (const [k, item] of Object.entries(v as Record<string, unknown>)) {
          if (k.startsWith("$")) {
            out[k] = item;
            continue;
          }
          if (keySchema && typeof keySchema.safeParse === "function") {
            const kr = keySchema.safeParse(k);
            if (!kr.success) {
              if (partialValues) continue;
              for (const issue of kr.error.issues) {
                issues.push({ ...issue, path: [k, ...issue.path] });
              }
              continue;
            }
          }
          if (partialValues && item === undefined) {
            continue;
          }
          if (valSchema && typeof valSchema.safeParse === "function") {
            const res = valSchema.safeParse(item);
            if (res.success) {
              out[k] = res.data;
            } else {
              for (const issue of res.error.issues) {
                issues.push({ ...issue, path: [k, ...issue.path] });
              }
            }
          } else {
            out[k] = item;
          }
        }
        if (issues.length > 0) throw new ZodError(issues);
        return out;
      },
      { _valueSchema: valSchema },
    );
  };

  const enumSchema = (values: readonly string[] | Record<string, string>) => {
    const allowed = Array.isArray(values) ? values : Object.values(values ?? {});
    const schema = makeSchema<string>("enum", (v) => {
      if (typeof v === "string" && allowed.includes(v)) return v;
      throw new ZodError([
        {
          code: "invalid_enum_value",
          path: [],
          message: `Expected one of [${allowed.join(", ")}]`,
        },
      ]);
    });
    (schema as unknown as { _values: string[] })._values = [...allowed];
    return schema;
  };

  const unionSchema = (options: ZodLikeSchema[]) =>
    makeSchema("union", (v) => {
      const issues: ZodIssue[] = [];
      for (const opt of options ?? []) {
        const res = opt?.safeParse?.(v);
        if (res?.success) return res.data;
        if (res && !res.success) {
          issues.push(...res.error.issues);
        }
      }
      throw new ZodError(
        issues.length > 0
          ? issues.slice(0, 4)
          : [{ code: "invalid_union", path: [], message: "Input did not match any union option" }],
      );
    });

  const literalSchema = (lit: unknown) => {
    const allowed = Array.isArray(lit) ? lit : [lit];
    const schema = makeSchema("literal", (v) => {
      if (allowed.includes(v)) return v;
      throw new ZodError([
        {
          code: "invalid_literal",
          path: [],
          message: `Expected literal ${allowed.map((a) => JSON.stringify(a)).join(" | ")}`,
        },
      ]);
    });
    (schema as unknown as { _values: unknown[] })._values = allowed;
    return schema;
  };

  const templateLiteralSchema = (parts: unknown[] = []) => {
    const pattern = `^${parts.map(templatePartToRegex).join("")}$`;
    const re = new RegExp(pattern);
    return makeSchema<string>("templateLiteral", (v) => {
      if (typeof v === "string" && re.test(v)) return v;
      throw new ZodError([
        {
          code: "invalid_string",
          path: [],
          message: `String did not match template literal /${pattern}/`,
        },
      ]);
    });
  };

  const anySchema = () => makeSchema("any", (v) => v);
  const tupleSchema = (items: ZodLikeSchema[]) =>
    makeSchema<unknown[]>("tuple", (v) => {
      if (!Array.isArray(v)) {
        throw new ZodError([{ code: "invalid_type", path: [], message: "Expected tuple array" }]);
      }
      const out: unknown[] = [];
      const issues: ZodIssue[] = [];
      for (let i = 0; i < (items ?? []).length; i++) {
        const res = items[i]?.safeParse?.(v[i]);
        if (!res || res.success) {
          out.push(res ? res.data : v[i]);
        } else {
          for (const issue of res.error.issues) {
            issues.push({ ...issue, path: [i, ...issue.path] });
          }
        }
      }
      if (issues.length > 0) throw new ZodError(issues);
      return out;
    });

  const zObj: Record<string, unknown> = {
    ZodError,
    ZodType,
    ZodObject,
    NEVER: ZOD_NEVER,
    prettifyError,
    object: (shape: Record<string, ZodLikeSchema> = {}) => buildObjectSchema(shape, "passthrough"),
    looseObject: (shape: Record<string, ZodLikeSchema> = {}) => buildObjectSchema(shape, "passthrough"),
    strictObject: (shape: Record<string, ZodLikeSchema> = {}) => buildObjectSchema(shape, "strict"),
    string: () => stringSchema(false),
    number: () => numberSchema(false),
    int: () => numberSchema(false).int(),
    float32: () => numberSchema(false),
    float64: () => numberSchema(false),
    boolean: () => booleanSchema(false),
    stringbool: () => booleanSchema(true),
    array: (item?: ZodLikeSchema) => arraySchema(item),
    record: (a?: ZodLikeSchema, b?: ZodLikeSchema) => recordSchema(a, b, false),
    partialRecord: (a?: ZodLikeSchema, b?: ZodLikeSchema) => recordSchema(a, b, true),
    enum: (vals: readonly string[] | Record<string, string>) => enumSchema(vals),
    nativeEnum: (vals: Record<string, string>) => enumSchema(vals),
    union: (opts: ZodLikeSchema[]) => unionSchema(opts),
    discriminatedUnion: (_key: string, opts: ZodLikeSchema[]) => unionSchema(opts),
    intersection: (a: ZodLikeSchema, b: ZodLikeSchema) =>
      makeSchema("intersection", (v) => {
        const ra = a.parse(v);
        const rb = b.parse(v);
        if (ra && typeof ra === "object" && rb && typeof rb === "object" && !Array.isArray(ra) && !Array.isArray(rb)) {
          return { ...(ra as Record<string, unknown>), ...(rb as Record<string, unknown>) };
        }
        return rb;
      }),
    literal: (val: unknown) => literalSchema(val),
    templateLiteral: (parts: unknown[]) => templateLiteralSchema(parts),
    tuple: (items: ZodLikeSchema[]) => tupleSchema(items),
    lazy: (getter: () => ZodLikeSchema) => makeSchema("lazy", (v) => getter().parse(v)),
    any: () => anySchema(),
    unknown: () => anySchema(),
    never: () =>
      makeSchema("never", () => {
        throw new ZodError([{ code: "invalid_type", path: [], message: "Expected never" }]);
      }),
    null: () =>
      makeSchema("null", (v) => {
        if (v === null) return null;
        throw new ZodError([{ code: "invalid_type", path: [], message: "Expected null" }]);
      }),
    undefined: () =>
      makeSchema("undefined", (v) => {
        if (v === undefined) return undefined;
        throw new ZodError([{ code: "invalid_type", path: [], message: "Expected undefined" }]);
      }),
    void: () =>
      makeSchema("void", (v) => {
        if (v === undefined) return undefined;
        throw new ZodError([{ code: "invalid_type", path: [], message: "Expected void" }]);
      }),
    date: () =>
      makeSchema("date", (v) => {
        if (v instanceof Date && !Number.isNaN(v.getTime())) return v;
        throw new ZodError([{ code: "invalid_type", path: [], message: "Expected Date" }]);
      }),
    preprocess: (fn: (v: unknown) => unknown, next: ZodLikeSchema) =>
      makeSchema("preprocess", (v) => next.parse(fn(v))),
    custom: (check?: (v: unknown) => boolean) =>
      makeSchema("custom", (v) => {
        if (typeof check === "function" && !check(v)) {
          throw new ZodError([{ code: "custom", path: [], message: "Custom validation failed" }]);
        }
        return v;
      }),
    coerce: {
      string: () => stringSchema(true),
      number: () => numberSchema(true),
      boolean: () => booleanSchema(true),
      date: () =>
        makeSchema("date", (v) => {
          const d = v instanceof Date ? v : new Date(String(v ?? ""));
          if (!Number.isNaN(d.getTime())) return d;
          throw new ZodError([{ code: "invalid_date", path: [], message: "Invalid date" }]);
        }),
    },
  };
  // Zod v4 exposes self-referential `z.z`
  zObj.z = zObj;
  return zObj;
}
