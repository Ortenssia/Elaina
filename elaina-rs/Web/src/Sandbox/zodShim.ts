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
  brand<_B extends string | number | symbol = string>(): ZodLikeSchema<T>;
  unwrap(): ZodLikeSchema;
  transform<U = unknown>(
    fn: (val: T, ctx: { addIssue: (issue: Partial<ZodIssue>) => void }) => U | Promise<U>,
  ): ZodLikeSchema<U>;
  refine(fn: (val: T) => boolean | Promise<boolean>, msg?: unknown): ZodLikeSchema<T>;
  superRefine(
    fn: (val: T, ctx: { addIssue: (issue: Partial<ZodIssue>) => void }) => void | Promise<void>,
  ): ZodLikeSchema<T>;
  pipe(next: ZodLikeSchema): ZodLikeSchema;
  min(n: number | bigint, msg?: unknown): ZodLikeSchema<T>;
  max(n: number | bigint, msg?: unknown): ZodLikeSchema<T>;
  gte(n: number | bigint, msg?: unknown): ZodLikeSchema<T>;
  lte(n: number | bigint, msg?: unknown): ZodLikeSchema<T>;
  gt(n: number | bigint, msg?: unknown): ZodLikeSchema<T>;
  lt(n: number | bigint, msg?: unknown): ZodLikeSchema<T>;
  length(n: number, msg?: unknown): ZodLikeSchema<T>;
  regex(re: RegExp, msg?: unknown): ZodLikeSchema<T>;
  email(msg?: unknown): ZodLikeSchema<T>;
  url(msg?: unknown): ZodLikeSchema<T>;
  uuid(msg?: unknown): ZodLikeSchema<T>;
  datetime(optsOrMsg?: unknown): ZodLikeSchema<T>;
  startsWith(prefix: string, msg?: unknown): ZodLikeSchema<T>;
  endsWith(suffix: string, msg?: unknown): ZodLikeSchema<T>;
  includes(sub: string, optsOrMsg?: unknown): ZodLikeSchema<T>;
  int(msg?: unknown): ZodLikeSchema<T>;
  finite(msg?: unknown): ZodLikeSchema<T>;
  positive(msg?: unknown): ZodLikeSchema<T>;
  nonnegative(msg?: unknown): ZodLikeSchema<T>;
  nonempty(msg?: unknown): ZodLikeSchema<T>;
  trim(): ZodLikeSchema<T>;
  toLowerCase(): ZodLikeSchema<T>;
  toUpperCase(): ZodLikeSchema<T>;
  passthrough(): ZodLikeSchema<T>;
  loose(): ZodLikeSchema<T>;
  strict(): ZodLikeSchema<T>;
  strip(): ZodLikeSchema<T>;
  catchall(schema: ZodLikeSchema): ZodLikeSchema<T>;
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

const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

function isValidIsoDatetime(raw: string, optsOrMsg?: unknown): boolean {
  const opts =
    optsOrMsg && typeof optsOrMsg === "object"
      ? (optsOrMsg as { offset?: boolean; local?: boolean; precision?: number })
      : null;
  const fracPart =
    typeof opts?.precision === "number" && opts.precision > 0
      ? `\\.\\d{${opts.precision}}`
      : opts?.precision === 0
        ? ""
        : "(?:\\.\\d+)?";
  const tzPart = opts?.local
    ? "(?:Z|[+-]\\d{2}:\\d{2})?"
    : opts?.offset
      ? "(?:Z|[+-]\\d{2}:\\d{2})"
      : "Z";
  const re = new RegExp(`^\\d{4}-\\d{2}-\\d{2}T\\d{2}:\\d{2}:\\d{2}${fracPart}${tzPart}$`);
  if (!re.test(raw)) return false;
  return !Number.isNaN(Date.parse(raw));
}

function makeSchema<T = unknown>(
  kind: string,
  parser: (input: unknown, schema: ZodLikeSchema<T>) => unknown,
  extra?: Partial<ZodLikeSchema<T>>,
  proto?: object,
  asyncParser?: (input: unknown, schema: ZodLikeSchema<T>) => Promise<unknown>,
): ZodLikeSchema<T> {
  const schema: ZodLikeSchema<T> = Object.create(proto ?? ZodType.prototype);
  const checkMin = (parsed: T, n: number | bigint, msg?: unknown): T => {
    if (typeof parsed === "number" && parsed < Number(n)) {
      throw new ZodError([
        { code: "too_small", path: [], message: extractMessage(msg, `Number must be >= ${n}`) },
      ]);
    }
    if (typeof parsed === "bigint" && parsed < BigInt(n)) {
      throw new ZodError([
        { code: "too_small", path: [], message: extractMessage(msg, `BigInt must be >= ${n}`) },
      ]);
    }
    if ((typeof parsed === "string" || Array.isArray(parsed)) && parsed.length < Number(n)) {
      throw new ZodError([
        { code: "too_small", path: [], message: extractMessage(msg, `Length must be >= ${n}`) },
      ]);
    }
    if ((parsed instanceof Set || parsed instanceof Map) && parsed.size < Number(n)) {
      throw new ZodError([
        { code: "too_small", path: [], message: extractMessage(msg, `Size must be >= ${n}`) },
      ]);
    }
    return parsed;
  };
  const checkMax = (parsed: T, n: number | bigint, msg?: unknown): T => {
    if (typeof parsed === "number" && parsed > Number(n)) {
      throw new ZodError([
        { code: "too_big", path: [], message: extractMessage(msg, `Number must be <= ${n}`) },
      ]);
    }
    if (typeof parsed === "bigint" && parsed > BigInt(n)) {
      throw new ZodError([
        { code: "too_big", path: [], message: extractMessage(msg, `BigInt must be <= ${n}`) },
      ]);
    }
    if ((typeof parsed === "string" || Array.isArray(parsed)) && parsed.length > Number(n)) {
      throw new ZodError([
        { code: "too_big", path: [], message: extractMessage(msg, `Length must be <= ${n}`) },
      ]);
    }
    if ((parsed instanceof Set || parsed instanceof Map) && parsed.size > Number(n)) {
      throw new ZodError([
        { code: "too_big", path: [], message: extractMessage(msg, `Size must be <= ${n}`) },
      ]);
    }
    return parsed;
  };
  const checkGt = (parsed: T, n: number | bigint, msg?: unknown): T => {
    if (typeof parsed === "number" && !(parsed > Number(n))) {
      throw new ZodError([
        { code: "too_small", path: [], message: extractMessage(msg, `Number must be > ${n}`) },
      ]);
    }
    if (typeof parsed === "bigint" && !(parsed > BigInt(n))) {
      throw new ZodError([
        { code: "too_small", path: [], message: extractMessage(msg, `BigInt must be > ${n}`) },
      ]);
    }
    return parsed;
  };
  const checkLt = (parsed: T, n: number | bigint, msg?: unknown): T => {
    if (typeof parsed === "number" && !(parsed < Number(n))) {
      throw new ZodError([
        { code: "too_big", path: [], message: extractMessage(msg, `Number must be < ${n}`) },
      ]);
    }
    if (typeof parsed === "bigint" && !(parsed < BigInt(n))) {
      throw new ZodError([
        { code: "too_big", path: [], message: extractMessage(msg, `BigInt must be < ${n}`) },
      ]);
    }
    return parsed;
  };
  const checkLength = (parsed: T, n: number, msg?: unknown): T => {
    if ((typeof parsed === "string" || Array.isArray(parsed)) && parsed.length !== n) {
      throw new ZodError([
        { code: "custom", path: [], message: extractMessage(msg, `Length must be ${n}`) },
      ]);
    }
    if ((parsed instanceof Set || parsed instanceof Map) && parsed.size !== n) {
      throw new ZodError([
        { code: "custom", path: [], message: extractMessage(msg, `Size must be ${n}`) },
      ]);
    }
    return parsed;
  };
  const checkRegex = (parsed: T, re: RegExp, msg?: unknown): T => {
    if (typeof parsed === "string" && !re.test(parsed)) {
      throw new ZodError([
        { code: "invalid_string", path: [], message: extractMessage(msg, `String does not match ${re}`) },
      ]);
    }
    return parsed;
  };
  const checkEmail = (parsed: T, msg?: unknown): T => {
    if (typeof parsed === "string" && !EMAIL_RE.test(parsed)) {
      throw new ZodError([
        { code: "invalid_string", path: [], message: extractMessage(msg, "Invalid email") },
      ]);
    }
    return parsed;
  };
  const checkUrl = (parsed: T, msg?: unknown): T => {
    if (typeof parsed === "string") {
      try {
        new URL(parsed);
      } catch {
        throw new ZodError([
          { code: "invalid_string", path: [], message: extractMessage(msg, "Invalid URL") },
        ]);
      }
    }
    return parsed;
  };
  const checkUuid = (parsed: T, msg?: unknown): T => {
    if (typeof parsed === "string" && !UUID_RE.test(parsed)) {
      throw new ZodError([
        { code: "invalid_string", path: [], message: extractMessage(msg, "Invalid UUID") },
      ]);
    }
    return parsed;
  };
  const checkDatetime = (parsed: T, optsOrMsg?: unknown): T => {
    if (typeof parsed === "string" && !isValidIsoDatetime(parsed, optsOrMsg)) {
      throw new ZodError([
        { code: "invalid_string", path: [], message: extractMessage(optsOrMsg, "Invalid datetime") },
      ]);
    }
    return parsed;
  };
  const checkStartsWith = (parsed: T, prefix: string, msg?: unknown): T => {
    if (typeof parsed === "string" && !parsed.startsWith(prefix)) {
      throw new ZodError([
        {
          code: "invalid_string",
          path: [],
          message: extractMessage(msg, `String must start with "${prefix}"`),
        },
      ]);
    }
    return parsed;
  };
  const checkEndsWith = (parsed: T, suffix: string, msg?: unknown): T => {
    if (typeof parsed === "string" && !parsed.endsWith(suffix)) {
      throw new ZodError([
        {
          code: "invalid_string",
          path: [],
          message: extractMessage(msg, `String must end with "${suffix}"`),
        },
      ]);
    }
    return parsed;
  };
  const checkIncludes = (parsed: T, sub: string, optsOrMsg?: unknown): T => {
    if (typeof parsed === "string") {
      const position =
        optsOrMsg && typeof optsOrMsg === "object" && typeof (optsOrMsg as { position?: unknown }).position === "number"
          ? (optsOrMsg as { position: number }).position
          : undefined;
      if (!parsed.includes(sub, position)) {
        throw new ZodError([
          {
            code: "invalid_string",
            path: [],
            message: extractMessage(optsOrMsg, `String must include "${sub}"`),
          },
        ]);
      }
    }
    return parsed;
  };
  const checkInt = (parsed: T, msg?: unknown): T => {
    if (typeof parsed === "number" && !Number.isInteger(parsed)) {
      throw new ZodError([
        { code: "invalid_type", path: [], message: extractMessage(msg, "Expected integer") },
      ]);
    }
    return parsed;
  };
  const checkFinite = (parsed: T, msg?: unknown): T => {
    if (typeof parsed === "number" && !Number.isFinite(parsed)) {
      throw new ZodError([
        { code: "invalid_type", path: [], message: extractMessage(msg, "Expected finite number") },
      ]);
    }
    return parsed;
  };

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
      const result = asyncParser ? await asyncParser(input, schema) : parser(input, schema);
      if (result === ZOD_NEVER) {
        throw new ZodError([{ code: "custom", path: [], message: "Invalid value (z.NEVER)" }]);
      }
      return result as T;
    },
    async safeParseAsync(input: unknown): Promise<ParseResult<T>> {
      try {
        return { success: true, data: await schema.parseAsync(input) };
      } catch (err) {
        return { success: false, error: toZodError(err) };
      }
    },
    default(val: unknown) {
      return makeSchema<T>(
        "default",
        (v) => (v === undefined ? cloneDefault(val) : schema.parse(v)),
        propagateBounds<T>(schema),
        undefined,
        async (v) => (v === undefined ? cloneDefault(val) : await schema.parseAsync(v)),
      );
    },
    prefault(val: unknown) {
      return makeSchema<T>(
        "prefault",
        (v) => schema.parse(v === undefined ? cloneDefault(val) : v),
        propagateBounds<T>(schema),
        undefined,
        async (v) => await schema.parseAsync(v === undefined ? cloneDefault(val) : v),
      );
    },
    optional() {
      return makeSchema<T | undefined>(
        "optional",
        (v) => (v === undefined ? undefined : schema.parse(v)),
        propagateBounds<T | undefined>(schema),
        undefined,
        async (v) => (v === undefined ? undefined : await schema.parseAsync(v)),
      );
    },
    nullable() {
      return makeSchema<T | null>(
        "nullable",
        (v) => (v === null ? null : schema.parse(v)),
        propagateBounds<T | null>(schema),
        undefined,
        async (v) => (v === null ? null : await schema.parseAsync(v)),
      );
    },
    nullish() {
      return makeSchema<T | null | undefined>(
        "nullish",
        (v) => (v == null ? v : schema.parse(v)),
        propagateBounds<T | null | undefined>(schema),
        undefined,
        async (v) => (v == null ? v : await schema.parseAsync(v)),
      );
    },
    catch(val: unknown) {
      const handleCatch = (v: unknown, err: unknown) => {
        const zErr = toZodError(err);
        return typeof val === "function"
          ? (val as (ctx: { input: unknown; error: ZodError }) => unknown)({
              input: v,
              error: zErr,
            })
          : cloneDefault(val);
      };
      return makeSchema<T>(
        "catch",
        (v) => {
          try {
            return schema.parse(v);
          } catch (err) {
            return handleCatch(v, err);
          }
        },
        propagateBounds<T>(schema, { _hasCatch: true }),
        undefined,
        async (v) => {
          try {
            return await schema.parseAsync(v);
          } catch (err) {
            return handleCatch(v, err);
          }
        },
      );
    },
    describe(text: string) {
      return makeSchema<T>(
        schema._kind,
        (v) => schema.parse(v),
        propagateBounds<T>(schema, { _description: text }),
        Object.getPrototypeOf(schema),
        async (v) => await schema.parseAsync(v),
      );
    },
    meta(info: Record<string, unknown>) {
      return makeSchema<T>(
        schema._kind,
        (v) => schema.parse(v),
        propagateBounds<T>(schema, { _meta: { ...(schema._meta ?? {}), ...(info ?? {}) } }),
        Object.getPrototypeOf(schema),
        async (v) => await schema.parseAsync(v),
      );
    },
    readonly() {
      return makeSchema<T>(
        "readonly",
        (v) => schema.parse(v),
        propagateBounds<T>(schema),
        undefined,
        async (v) => await schema.parseAsync(v),
      );
    },
    brand() {
      return makeSchema<T>(
        "branded",
        (v) => schema.parse(v),
        propagateBounds<T>(schema),
        Object.getPrototypeOf(schema),
        async (v) => await schema.parseAsync(v),
      );
    },
    unwrap() {
      return schema._inner ?? schema;
    },
    transform<U = unknown>(
      fn: (val: T, ctx: { addIssue: (issue: Partial<ZodIssue>) => void }) => U | Promise<U>,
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
          if (out === (ZOD_NEVER as unknown)) {
            throw new ZodError([{ code: "custom", path: [], message: "Transform aborted with z.NEVER" }]);
          }
          return out;
        },
        { _inner: schema },
        undefined,
        async (v) => {
          const parsed = await schema.parseAsync(v);
          const issues: ZodIssue[] = [];
          const out = await fn(parsed, {
            addIssue(issue) {
              issues.push({
                code: issue.code ?? "custom",
                path: issue.path ?? [],
                message: issue.message ?? "Transform validation failed",
              });
            },
          });
          if (issues.length > 0) throw new ZodError(issues);
          if (out === (ZOD_NEVER as unknown)) {
            throw new ZodError([{ code: "custom", path: [], message: "Transform aborted with z.NEVER" }]);
          }
          return out;
        },
      );
    },
    refine(fn: (val: T) => boolean | Promise<boolean>, msg?: unknown) {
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
        undefined,
        async (v) => {
          const parsed = await schema.parseAsync(v);
          const ok = await fn(parsed);
          if (!ok) {
            throw new ZodError([
              { code: "custom", path: [], message: extractMessage(msg, "Invalid value") },
            ]);
          }
          return parsed;
        },
      );
    },
    superRefine(
      fn: (val: T, ctx: { addIssue: (issue: Partial<ZodIssue>) => void }) => void | Promise<void>,
    ) {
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
        undefined,
        async (v) => {
          const parsed = await schema.parseAsync(v);
          const issues: ZodIssue[] = [];
          await fn(parsed, {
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
      );
    },
    pipe(next: ZodLikeSchema) {
      return makeSchema(
        "pipe",
        (v) => next.parse(schema.parse(v)),
        {
          _inner: next,
          _minNum: next._minNum ?? schema._minNum,
          _maxNum: next._maxNum ?? schema._maxNum,
          _shape: next._shape,
        },
        undefined,
        async (v) => await next.parseAsync(await schema.parseAsync(v)),
      );
    },
    min(n: number | bigint, msg?: unknown) {
      const numericBound = typeof n === "number" ? n : undefined;
      return makeSchema<T>(
        schema._kind,
        (v) => checkMin(schema.parse(v), n, msg),
        propagateBounds<T>(schema, {
          _minNum:
            numericBound !== undefined
              ? schema._minNum !== undefined
                ? Math.max(schema._minNum, numericBound)
                : numericBound
              : schema._minNum,
        }),
        undefined,
        async (v) => checkMin(await schema.parseAsync(v), n, msg),
      );
    },
    max(n: number | bigint, msg?: unknown) {
      const numericBound = typeof n === "number" ? n : undefined;
      return makeSchema<T>(
        schema._kind,
        (v) => checkMax(schema.parse(v), n, msg),
        propagateBounds<T>(schema, {
          _maxNum:
            numericBound !== undefined
              ? schema._maxNum !== undefined
                ? Math.min(schema._maxNum, numericBound)
                : numericBound
              : schema._maxNum,
        }),
        undefined,
        async (v) => checkMax(await schema.parseAsync(v), n, msg),
      );
    },
    gte(n: number | bigint, msg?: unknown) {
      return schema.min(n, msg);
    },
    lte(n: number | bigint, msg?: unknown) {
      return schema.max(n, msg);
    },
    gt(n: number | bigint, msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => checkGt(schema.parse(v), n, msg),
        propagateBounds<T>(schema),
        undefined,
        async (v) => checkGt(await schema.parseAsync(v), n, msg),
      );
    },
    lt(n: number | bigint, msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => checkLt(schema.parse(v), n, msg),
        propagateBounds<T>(schema),
        undefined,
        async (v) => checkLt(await schema.parseAsync(v), n, msg),
      );
    },
    length(n: number, msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => checkLength(schema.parse(v), n, msg),
        propagateBounds<T>(schema),
        undefined,
        async (v) => checkLength(await schema.parseAsync(v), n, msg),
      );
    },
    regex(re: RegExp, msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => checkRegex(schema.parse(v), re, msg),
        propagateBounds<T>(schema),
        undefined,
        async (v) => checkRegex(await schema.parseAsync(v), re, msg),
      );
    },
    email(msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => checkEmail(schema.parse(v), msg),
        propagateBounds<T>(schema),
        undefined,
        async (v) => checkEmail(await schema.parseAsync(v), msg),
      );
    },
    url(msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => checkUrl(schema.parse(v), msg),
        propagateBounds<T>(schema),
        undefined,
        async (v) => checkUrl(await schema.parseAsync(v), msg),
      );
    },
    uuid(msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => checkUuid(schema.parse(v), msg),
        propagateBounds<T>(schema),
        undefined,
        async (v) => checkUuid(await schema.parseAsync(v), msg),
      );
    },
    datetime(optsOrMsg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => checkDatetime(schema.parse(v), optsOrMsg),
        propagateBounds<T>(schema),
        undefined,
        async (v) => checkDatetime(await schema.parseAsync(v), optsOrMsg),
      );
    },
    startsWith(prefix: string, msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => checkStartsWith(schema.parse(v), prefix, msg),
        propagateBounds<T>(schema),
        undefined,
        async (v) => checkStartsWith(await schema.parseAsync(v), prefix, msg),
      );
    },
    endsWith(suffix: string, msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => checkEndsWith(schema.parse(v), suffix, msg),
        propagateBounds<T>(schema),
        undefined,
        async (v) => checkEndsWith(await schema.parseAsync(v), suffix, msg),
      );
    },
    includes(sub: string, optsOrMsg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => checkIncludes(schema.parse(v), sub, optsOrMsg),
        propagateBounds<T>(schema),
        undefined,
        async (v) => checkIncludes(await schema.parseAsync(v), sub, optsOrMsg),
      );
    },
    int(msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => checkInt(schema.parse(v), msg),
        propagateBounds<T>(schema),
        undefined,
        async (v) => checkInt(await schema.parseAsync(v), msg),
      );
    },
    finite(msg?: unknown) {
      return makeSchema<T>(
        schema._kind,
        (v) => checkFinite(schema.parse(v), msg),
        propagateBounds<T>(schema),
        undefined,
        async (v) => checkFinite(await schema.parseAsync(v), msg),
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
        undefined,
        async (v) => {
          const parsed = await schema.parseAsync(v);
          return typeof parsed === "string" ? parsed.trim() : parsed;
        },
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
        undefined,
        async (v) => {
          const parsed = await schema.parseAsync(v);
          return typeof parsed === "string" ? parsed.toLowerCase() : parsed;
        },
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
        undefined,
        async (v) => {
          const parsed = await schema.parseAsync(v);
          return typeof parsed === "string" ? parsed.toUpperCase() : parsed;
        },
      );
    },
    passthrough() {
      if (!schema._shape) return schema;
      return buildObjectSchema(schema._shape, "passthrough") as ZodLikeSchema<T>;
    },
    loose() {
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
    catchall(catchallSchema: ZodLikeSchema) {
      if (!schema._shape) return schema;
      return buildObjectSchema(schema._shape, "passthrough", catchallSchema) as ZodLikeSchema<T>;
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
  catchallSchema?: ZodLikeSchema,
): ZodLikeSchema<Record<string, unknown>> {
  return makeSchema<Record<string, unknown>>(
    "object",
    (input) => {
      if (!input || typeof input !== "object" || Array.isArray(input)) {
        throw new ZodError([{ code: "invalid_type", path: [], message: "Expected object" }]);
      }
      const src = input as Record<string, unknown>;
      const out: Record<string, unknown> = unknownKeys === "strip" && !catchallSchema ? {} : { ...src };
      const issues: ZodIssue[] = [];

      if (catchallSchema && typeof catchallSchema.safeParse === "function") {
        for (const k of Object.keys(src)) {
          if (k in shape) continue;
          const res = catchallSchema.safeParse(src[k]);
          if (res.success) {
            out[k] = res.data;
          } else {
            for (const issue of res.error.issues) {
              issues.push({ ...issue, path: [k, ...issue.path] });
            }
          }
        }
      } else if (unknownKeys === "strict") {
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
    async (input) => {
      if (!input || typeof input !== "object" || Array.isArray(input)) {
        throw new ZodError([{ code: "invalid_type", path: [], message: "Expected object" }]);
      }
      const src = input as Record<string, unknown>;
      const out: Record<string, unknown> = unknownKeys === "strip" && !catchallSchema ? {} : { ...src };
      const issues: ZodIssue[] = [];

      if (catchallSchema && typeof catchallSchema.safeParseAsync === "function") {
        for (const k of Object.keys(src)) {
          if (k in shape) continue;
          const res = await catchallSchema.safeParseAsync(src[k]);
          if (res.success) {
            out[k] = res.data;
          } else {
            for (const issue of res.error.issues) {
              issues.push({ ...issue, path: [k, ...issue.path] });
            }
          }
        }
      } else if (unknownKeys === "strict") {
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
        if (fieldSchema && typeof fieldSchema.safeParseAsync === "function") {
          const parsed = await fieldSchema.safeParseAsync(src[key]);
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

  const bigintSchema = (coerce = false) =>
    makeSchema<bigint>("bigint", (v) => {
      if (typeof v === "bigint") return v;
      if (coerce) {
        try {
          if (typeof v === "number" || typeof v === "string" || typeof v === "boolean") {
            return BigInt(v);
          }
        } catch {
          // fall through to ZodError
        }
      }
      throw new ZodError([{ code: "invalid_type", path: [], message: "Expected bigint" }]);
    });

  const symbolSchema = () =>
    makeSchema<symbol>("symbol", (v) => {
      if (typeof v === "symbol") return v;
      throw new ZodError([{ code: "invalid_type", path: [], message: "Expected symbol" }]);
    });

  const instanceofSchema = (ctor: unknown, msg?: unknown) =>
    makeSchema("instanceof", (v) => {
      if (typeof ctor === "function" && v instanceof (ctor as new (...a: unknown[]) => unknown)) {
        return v;
      }
      const name = typeof ctor === "function" && ctor.name ? ctor.name : "class";
      throw new ZodError([
        {
          code: "custom",
          path: [],
          message: extractMessage(msg, `Input not instance of ${name}`),
        },
      ]);
    });

  const arraySchema = (itemSchema?: ZodLikeSchema) =>
    makeSchema<unknown[]>(
      "array",
      (v) => {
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
      },
      undefined,
      undefined,
      async (v) => {
        if (!Array.isArray(v)) {
          throw new ZodError([{ code: "invalid_type", path: [], message: "Expected array" }]);
        }
        if (!itemSchema) return [...v];
        const out: unknown[] = [];
        const issues: ZodIssue[] = [];
        for (let i = 0; i < v.length; i++) {
          const res = await itemSchema.safeParseAsync(v[i]);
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
      },
    );

  const mapSchema = (keySchema?: ZodLikeSchema, valSchema?: ZodLikeSchema) =>
    makeSchema<Map<unknown, unknown>>(
      "map",
      (v) => {
        if (!(v instanceof Map)) {
          throw new ZodError([{ code: "invalid_type", path: [], message: "Expected Map" }]);
        }
        const out = new Map<unknown, unknown>();
        const issues: ZodIssue[] = [];
        let idx = 0;
        for (const [k, item] of v.entries()) {
          let parsedK = k;
          let parsedV = item;
          let ok = true;
          if (keySchema && typeof keySchema.safeParse === "function") {
            const kr = keySchema.safeParse(k);
            if (kr.success) parsedK = kr.data;
            else {
              ok = false;
              for (const issue of kr.error.issues) {
                issues.push({ ...issue, path: [idx, "key", ...issue.path] });
              }
            }
          }
          if (valSchema && typeof valSchema.safeParse === "function") {
            const vr = valSchema.safeParse(item);
            if (vr.success) parsedV = vr.data;
            else {
              ok = false;
              for (const issue of vr.error.issues) {
                issues.push({ ...issue, path: [idx, "value", ...issue.path] });
              }
            }
          }
          if (ok) out.set(parsedK, parsedV);
          idx += 1;
        }
        if (issues.length > 0) throw new ZodError(issues);
        return out;
      },
      undefined,
      undefined,
      async (v) => {
        if (!(v instanceof Map)) {
          throw new ZodError([{ code: "invalid_type", path: [], message: "Expected Map" }]);
        }
        const out = new Map<unknown, unknown>();
        const issues: ZodIssue[] = [];
        let idx = 0;
        for (const [k, item] of v.entries()) {
          let parsedK = k;
          let parsedV = item;
          let ok = true;
          if (keySchema && typeof keySchema.safeParseAsync === "function") {
            const kr = await keySchema.safeParseAsync(k);
            if (kr.success) parsedK = kr.data;
            else {
              ok = false;
              for (const issue of kr.error.issues) {
                issues.push({ ...issue, path: [idx, "key", ...issue.path] });
              }
            }
          }
          if (valSchema && typeof valSchema.safeParseAsync === "function") {
            const vr = await valSchema.safeParseAsync(item);
            if (vr.success) parsedV = vr.data;
            else {
              ok = false;
              for (const issue of vr.error.issues) {
                issues.push({ ...issue, path: [idx, "value", ...issue.path] });
              }
            }
          }
          if (ok) out.set(parsedK, parsedV);
          idx += 1;
        }
        if (issues.length > 0) throw new ZodError(issues);
        return out;
      },
    );

  const setSchema = (valSchema?: ZodLikeSchema) =>
    makeSchema<Set<unknown>>(
      "set",
      (v) => {
        if (!(v instanceof Set)) {
          throw new ZodError([{ code: "invalid_type", path: [], message: "Expected Set" }]);
        }
        const out = new Set<unknown>();
        const issues: ZodIssue[] = [];
        let idx = 0;
        for (const item of v.values()) {
          if (valSchema && typeof valSchema.safeParse === "function") {
            const vr = valSchema.safeParse(item);
            if (vr.success) out.add(vr.data);
            else {
              for (const issue of vr.error.issues) {
                issues.push({ ...issue, path: [idx, ...issue.path] });
              }
            }
          } else {
            out.add(item);
          }
          idx += 1;
        }
        if (issues.length > 0) throw new ZodError(issues);
        return out;
      },
      undefined,
      undefined,
      async (v) => {
        if (!(v instanceof Set)) {
          throw new ZodError([{ code: "invalid_type", path: [], message: "Expected Set" }]);
        }
        const out = new Set<unknown>();
        const issues: ZodIssue[] = [];
        let idx = 0;
        for (const item of v.values()) {
          if (valSchema && typeof valSchema.safeParseAsync === "function") {
            const vr = await valSchema.safeParseAsync(item);
            if (vr.success) out.add(vr.data);
            else {
              for (const issue of vr.error.issues) {
                issues.push({ ...issue, path: [idx, ...issue.path] });
              }
            }
          } else {
            out.add(item);
          }
          idx += 1;
        }
        if (issues.length > 0) throw new ZodError(issues);
        return out;
      },
    );

  const promiseSchema = (inner?: ZodLikeSchema) =>
    makeSchema<Promise<unknown>>(
      "promise",
      (v) => {
        if (!v || (typeof v !== "object" && typeof v !== "function") || typeof (v as PromiseLike<unknown>).then !== "function") {
          throw new ZodError([{ code: "invalid_type", path: [], message: "Expected Promise" }]);
        }
        return Promise.resolve(v).then((resolved) =>
          inner ? inner.parseAsync(resolved) : resolved,
        );
      },
      { _inner: inner },
      undefined,
      async (v) => {
        if (!v || (typeof v !== "object" && typeof v !== "function") || typeof (v as PromiseLike<unknown>).then !== "function") {
          throw new ZodError([{ code: "invalid_type", path: [], message: "Expected Promise" }]);
        }
        const resolved = await v;
        return inner ? await inner.parseAsync(resolved) : resolved;
      },
    );

  const functionSchema = (
    argsSchema?: ZodLikeSchema,
    returnsSchema?: ZodLikeSchema,
  ): ZodLikeSchema<(...args: unknown[]) => unknown> => {
    const schema = makeSchema<(...args: unknown[]) => unknown>("function", (v) => {
      if (typeof v !== "function") {
        throw new ZodError([{ code: "invalid_type", path: [], message: "Expected function" }]);
      }
      const fn = v as (...a: unknown[]) => unknown;
      if (!argsSchema && !returnsSchema) return fn;
      return function (this: unknown, ...callArgs: unknown[]) {
        const parsedArgs = argsSchema ? (argsSchema.parse(callArgs) as unknown[]) : callArgs;
        const ret = fn.apply(this, parsedArgs);
        return returnsSchema ? returnsSchema.parse(ret) : ret;
      };
    }) as ZodLikeSchema<(...args: unknown[]) => unknown> & {
      args: (...items: ZodLikeSchema[]) => ZodLikeSchema<(...args: unknown[]) => unknown>;
      returns: (ret: ZodLikeSchema) => ZodLikeSchema<(...args: unknown[]) => unknown>;
      implement: <F extends (...args: unknown[]) => unknown>(fn: F) => F;
    };
    schema.args = (...items: ZodLikeSchema[]) => functionSchema(tupleSchema(items), returnsSchema);
    schema.returns = (ret: ZodLikeSchema) => functionSchema(argsSchema, ret);
    schema.implement = <F extends (...args: unknown[]) => unknown>(fn: F): F =>
      schema.parse(fn) as F;
    return schema;
  };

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
      undefined,
      async (v) => {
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
          if (keySchema && typeof keySchema.safeParseAsync === "function") {
            const kr = await keySchema.safeParseAsync(k);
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
          if (valSchema && typeof valSchema.safeParseAsync === "function") {
            const res = await valSchema.safeParseAsync(item);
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
    makeSchema(
      "union",
      (v) => {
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
      },
      undefined,
      undefined,
      async (v) => {
        const issues: ZodIssue[] = [];
        for (const opt of options ?? []) {
          const res = await opt?.safeParseAsync?.(v);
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
      },
    );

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
    makeSchema<unknown[]>(
      "tuple",
      (v) => {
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
      },
      undefined,
      undefined,
      async (v) => {
        if (!Array.isArray(v)) {
          throw new ZodError([{ code: "invalid_type", path: [], message: "Expected tuple array" }]);
        }
        const out: unknown[] = [];
        const issues: ZodIssue[] = [];
        for (let i = 0; i < (items ?? []).length; i++) {
          const res = await items[i]?.safeParseAsync?.(v[i]);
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
      },
    );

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
    bigint: () => bigintSchema(false),
    symbol: () => symbolSchema(),
    boolean: () => booleanSchema(false),
    stringbool: () => booleanSchema(true),
    array: (item?: ZodLikeSchema) => arraySchema(item),
    map: (keySchema?: ZodLikeSchema, valSchema?: ZodLikeSchema) => mapSchema(keySchema, valSchema),
    set: (valSchema?: ZodLikeSchema) => setSchema(valSchema),
    promise: (inner?: ZodLikeSchema) => promiseSchema(inner),
    function: (args?: ZodLikeSchema, returns?: ZodLikeSchema) => functionSchema(args, returns),
    instanceof: (ctor: unknown, msg?: unknown) => instanceofSchema(ctor, msg),
    record: (a?: ZodLikeSchema, b?: ZodLikeSchema) => recordSchema(a, b, false),
    partialRecord: (a?: ZodLikeSchema, b?: ZodLikeSchema) => recordSchema(a, b, true),
    enum: (vals: readonly string[] | Record<string, string>) => enumSchema(vals),
    nativeEnum: (vals: Record<string, string>) => enumSchema(vals),
    union: (opts: ZodLikeSchema[]) => unionSchema(opts),
    discriminatedUnion: (_key: string, opts: ZodLikeSchema[]) => unionSchema(opts),
    intersection: (a: ZodLikeSchema, b: ZodLikeSchema) =>
      makeSchema(
        "intersection",
        (v) => {
          const ra = a.parse(v);
          const rb = b.parse(v);
          if (ra && typeof ra === "object" && rb && typeof rb === "object" && !Array.isArray(ra) && !Array.isArray(rb)) {
            return { ...(ra as Record<string, unknown>), ...(rb as Record<string, unknown>) };
          }
          return rb;
        },
        undefined,
        undefined,
        async (v) => {
          const ra = await a.parseAsync(v);
          const rb = await b.parseAsync(v);
          if (ra && typeof ra === "object" && rb && typeof rb === "object" && !Array.isArray(ra) && !Array.isArray(rb)) {
            return { ...(ra as Record<string, unknown>), ...(rb as Record<string, unknown>) };
          }
          return rb;
        },
      ),
    literal: (val: unknown) => literalSchema(val),
    templateLiteral: (parts: unknown[]) => templateLiteralSchema(parts),
    tuple: (items: ZodLikeSchema[]) => tupleSchema(items),
    lazy: (getter: () => ZodLikeSchema) =>
      makeSchema(
        "lazy",
        (v) => getter().parse(v),
        undefined,
        undefined,
        async (v) => await getter().parseAsync(v),
      ),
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
      makeSchema(
        "preprocess",
        (v) => next.parse(fn(v)),
        undefined,
        undefined,
        async (v) => await next.parseAsync(await fn(v)),
      ),
    custom: (check?: (v: unknown) => boolean | Promise<boolean>) =>
      makeSchema(
        "custom",
        (v) => {
          if (typeof check === "function" && !check(v)) {
            throw new ZodError([{ code: "custom", path: [], message: "Custom validation failed" }]);
          }
          return v;
        },
        undefined,
        undefined,
        async (v) => {
          if (typeof check === "function" && !(await check(v))) {
            throw new ZodError([{ code: "custom", path: [], message: "Custom validation failed" }]);
          }
          return v;
        },
      ),
    coerce: {
      string: () => stringSchema(true),
      number: () => numberSchema(true),
      bigint: () => bigintSchema(true),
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
