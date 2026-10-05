import { chromium } from "playwright";

// Playwright checks drive the system browser: the playwright package downloads
// none. ELAINA_TEST_BROWSER overrides the executable. Only local hosts resolve,
// so no check depends on the network (such as the Google Fonts stylesheet).
export const launchTestBrowser = () => chromium.launch({
  headless: true,
  args: ["--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1, EXCLUDE localhost"],
  ...(process.env.ELAINA_TEST_BROWSER
    ? { executablePath: process.env.ELAINA_TEST_BROWSER }
    : { channel: process.platform === "win32" ? "msedge" : "chrome" }),
});
