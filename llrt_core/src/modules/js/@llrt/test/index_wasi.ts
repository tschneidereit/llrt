import * as chai from "chai";
import { JestChaiExpect } from "../expect/jest-expect";
import { JestAsymmetricMatchers } from "../expect/jest-asymmetric-matchers";

type Test = TestSettings & {
  desc: string;
  fn: (done?: (error?: any) => void) => Promise<void> | void;
};

type TestSettings = {
  only?: boolean;
  skip?: boolean;
  timeout?: number;
};

type SuiteFunctionWithOptions = SuiteFunction & {
  skip?: SuiteFunction;
  only?: SuiteFunction;
};

type SuiteFunction = (
  desc: string,
  fn: () => Promise<void> | void,
  timeout?: number
) => void;

type TestSuite = TestSettings &
  TestSetup & {
    tests?: Test[];
    suites?: TestSuite[];
    parent?: TestSuite;
    containsOnly?: boolean;
    desc: string;
  };

type TestSetup = {
  afterAll?: MaybeAsyncFunction[];
  afterEach?: MaybeAsyncFunction[];
  beforeAll?: MaybeAsyncFunction[];
  beforeEach?: MaybeAsyncFunction[];
};

type RootSuite = TestSettings &
  TestSetup &
  Required<Omit<TestSuite, "parent" | keyof TestSettings | keyof TestSetup>> & {
    onlyCount: number;
    testCount: number;
    skipCount: number;
    module: string;
  };

type MaybeAsyncFunction = () => Promise<void> | void;

type RunnerCounts = {
  testCount: number;
  skipCount: number;
  passCount: number;
  failCount: number;
};

class WasiTestRunner {
  private static DEFAULT_TIMEOUT_MS =
    parseInt((process.env as any).TEST_TIMEOUT) || 5000;

  private static EMPTY_ARROW_FN_REGEX = /^(async)?\s*\(\s*\)\s*=>/m;
  private static EMPTY_FN_REGEX =
    /^(async)?\s*function\s*[a-zA-Z0-9_-]*\s*\(\s*\)\s*\{/m;

  private static EXPECT = (() => {
    chai.use(JestChaiExpect);
    chai.use(JestAsymmetricMatchers);
    const expect = chai.expect as (value: any, message?: string) => any;
    return Object.assign(expect, chai.expect);
  })();

  private rootSuite: RootSuite = WasiTestRunner.createRootSuite();
  private currentSuite!: TestSuite;
  private currentSuites: TestSuite[] = [];
  private suiteLoadPromises: (() => Promise<void>)[] = [];
  private describe: SuiteFunctionWithOptions;
  private testFunction: SuiteFunctionWithOptions;
  private onlyCount = 0;
  private counts: RunnerCounts = {
    testCount: 0,
    skipCount: 0,
    passCount: 0,
    failCount: 0,
  };

  static createRootSuite(): RootSuite {
    return {
      tests: [],
      suites: [],
      containsOnly: false,
      desc: "root",
      testCount: 0,
      skipCount: 0,
      onlyCount: 0,
      module: "",
    };
  }

  constructor() {
    const testFunction = this.createTestFunction();
    testFunction.only = this.createTestFunction({ only: true });
    testFunction.skip = this.createTestFunction({ skip: true });

    const describe = this.createDescribe();
    describe.only = this.createDescribe({ only: true });
    describe.skip = this.createDescribe({ skip: true });

    this.describe = describe;
    this.testFunction = testFunction;
  }

  private createDescribe({
    only = false,
    skip = false,
  }: TestSettings = {}): SuiteFunctionWithOptions {
    return (desc: string, fn: () => Promise<void> | void, timeout?: number) => {
      this.suiteLoadPromises.push(async () => {
        let parent: TestSuite = this.currentSuites.shift() ?? this.rootSuite;
        this.currentSuite = {
          tests: [],
          suites: [],
          parent,
          only: only || parent.only,
          skip,
          desc,
          timeout: timeout || parent.timeout,
        };
        parent.suites!!.push(this.currentSuite);
        let beforeLength = this.suiteLoadPromises.length;

        await fn();
        let afterLength = this.suiteLoadPromises.length;

        let items = this.suiteLoadPromises.splice(
          beforeLength,
          afterLength - beforeLength
        );
        if (items.length) {
          this.suiteLoadPromises.unshift(...items);
          let subSuites = new Array(items.length).fill(this.currentSuite);
          this.currentSuites.unshift(...subSuites);
        }
      });
    };
  }

  private createTestFunction({
    only = false,
    skip = false,
  }: TestSettings = {}): SuiteFunctionWithOptions {
    return (
      desc: string,
      fn: (done?: (error?: any) => void) => Promise<void> | void,
      timeout?: number
    ) => {
      let suite: TestSuite = this.currentSuite;
      this.rootSuite.testCount++;
      if (skip || suite?.skip) {
        this.rootSuite.skipCount++;
        return;
      }

      let onlyValue = only || suite.only;
      if (onlyValue) {
        this.onlyCount++;
        this.rootSuite.onlyCount++;
        suite.containsOnly = true;
        let p = suite.parent;
        while (p) {
          p.containsOnly = true;
          p = p?.parent;
        }
      }

      const test: Test = {
        desc,
        fn,
        only: onlyValue,
        timeout: timeout || suite.timeout,
      };
      suite.tests?.push(test);
    };
  }

  private async runHook(
    testSuite: TestSuite,
    hook: keyof TestSetup,
    timeout?: number
  ) {
    const hooks: MaybeAsyncFunction[] = [];
    const walkParents = hook === "beforeEach" || hook === "afterEach";
    let current: TestSuite | undefined = testSuite;
    while (current) {
      if (current[hook]) {
        hooks.unshift(...current[hook]!);
      }
      current = walkParents ? current.parent : undefined;
    }
    for (const fn of hooks) {
      await this.executeAsyncOrCallbackFn(fn, timeout);
    }
  }

  private async executeAsyncOrCallbackFn(
    fn: Function,
    timeout: number = WasiTestRunner.DEFAULT_TIMEOUT_MS
  ) {
    const fnBody = fn.toString();
    const usesArgument = !(
      WasiTestRunner.EMPTY_ARROW_FN_REGEX.test(fnBody) ||
      WasiTestRunner.EMPTY_FN_REGEX.test(fnBody)
    );
    WasiTestRunner.EMPTY_ARROW_FN_REGEX.lastIndex = -1;
    WasiTestRunner.EMPTY_FN_REGEX.lastIndex = -1;

    const timeoutMessage = `Timeout after ${timeout}ms`;

    if (usesArgument) {
      await new Promise<void>((resolve, reject) => {
        const timeoutId = setTimeout(() => reject(timeoutMessage), timeout);
        const resolveWrapper = (error: any) => {
          clearTimeout(timeoutId);
          if (error) {
            return reject(error);
          }
          resolve();
        };
        Promise.resolve(fn(resolveWrapper)).catch(reject);
      });
    } else {
      let timeoutId: Timeout;
      const timeoutPromise = new Promise<void>((_, reject) => {
        timeoutId = setTimeout(() => reject(timeoutMessage), timeout);
      });
      try {
        await Promise.race([Promise.resolve(fn()), timeoutPromise]);
      } catch (e) {
        clearTimeout(timeoutId!);
        throw e;
      }
      clearTimeout(timeoutId!);
    }
  }

  private getEntryName(entry: string) {
    const index = Math.max(entry.lastIndexOf("/"), entry.lastIndexOf("\\"));
    return index !== -1 ? entry.substring(index + 1) : entry;
  }

  private printPass(entry: string, testPath: string[]) {
    console.log(`PASS ${this.getEntryName(entry)} :: ${testPath.join(" > ")}`);
  }

  private printFail(entry: string, testPath: string[], error: any) {
    const name = error?.name || "Error";
    const message = error?.message || String(error);
    console.error(
      `FAIL ${this.getEntryName(entry)} :: ${testPath.join(" > ")}\n${name}: ${message}`
    );
    if (error?.stack) {
      console.error(error.stack);
    }
  }

  private async runTests(
    entry: string,
    testSuite: TestSuite,
    tests: Test[] = [],
    path: string[]
  ) {
    for (const test of tests) {
      if (test.skip || (this.onlyCount > 0 && !test.only)) {
        continue;
      }
      this.counts.testCount++;
      const testPath = [...path, test.desc];
      try {
        await this.runHook(testSuite, "beforeEach", test.timeout);
        await this.executeAsyncOrCallbackFn(test.fn, test.timeout);
        await this.runHook(testSuite, "afterEach", test.timeout);
        this.counts.passCount++;
        this.printPass(entry, testPath);
      } catch (error) {
        this.counts.failCount++;
        this.printFail(entry, testPath, error);
      }
    }
  }

  private async runSuite(entry: string, suite: TestSuite, path: string[]) {
    await this.runHook(suite, "beforeAll", suite.timeout);
    await this.runTests(entry, suite, suite.tests, path);

    for (const child of suite.suites ?? []) {
      if (
        child.skip ||
        (this.onlyCount > 0 && !child.only && !child.containsOnly)
      ) {
        continue;
      }
      await this.runSuite(entry, child, [...path, child.desc]);
    }

    await this.runHook(suite, "afterAll", suite.timeout);
  }

  private async runRootSuite(entry: string) {
    await this.runSuite(entry, this.rootSuite, [this.rootSuite.module]);
  }

  private resetGlobals() {
    const global: any = globalThis;
    delete global.it;
    delete global.expect;
    delete global.test;
    delete global.describe;
    delete global.beforeEach;
    delete global.beforeAll;
    delete global.afterEach;
    delete global.afterAll;
  }

  async runEntry(entry: string) {
    const global: any = globalThis;
    this.rootSuite = WasiTestRunner.createRootSuite();
    this.currentSuite = this.rootSuite;
    this.currentSuites = [];
    this.suiteLoadPromises = [];
    this.onlyCount = 0;

    this.rootSuite.module = this.getEntryName(entry);

    global.it = this.testFunction;
    global.test = this.testFunction;
    global.describe = this.describe;
    global.expect = WasiTestRunner.EXPECT;

    global.beforeEach = (cb: MaybeAsyncFunction) => {
      (this.currentSuite.beforeEach ??= []).push(cb);
    };
    global.beforeAll = (cb: MaybeAsyncFunction) => {
      (this.currentSuite.beforeAll ??= []).push(cb);
    };
    global.afterEach = (cb: MaybeAsyncFunction) => {
      (this.currentSuite.afterEach ??= []).push(cb);
    };
    global.afterAll = (cb: MaybeAsyncFunction) => {
      (this.currentSuite.afterAll ??= []).push(cb);
    };

    try {
      await import(entry);

      while (this.suiteLoadPromises.length > 0) {
        const suitePromise = this.suiteLoadPromises.shift()!;
        await suitePromise();
      }

      this.counts.skipCount += this.rootSuite.skipCount;
      await this.runRootSuite(entry);
    } finally {
      this.resetGlobals();
    }
  }

  printSummary() {
    const { passCount, failCount, skipCount, testCount } = this.counts;
    console.log(
      `\nWASI test summary: ${passCount} passed, ${failCount} failed, ${skipCount} skipped, ${testCount} executed`
    );
    if (failCount > 0) {
      process.exitCode = 1;
    }
  }
}

const entries = (globalThis as any).__testEntries as string[];
if (!entries || entries.length === 0) {
  console.log("No tests found");
} else {
  const runner = new WasiTestRunner();
  for (const entry of entries) {
    await runner.runEntry(entry);
  }
  runner.printSummary();
}
