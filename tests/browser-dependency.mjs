// Optional browser-test dependency.
const browserModule = await import(process.env.CG_PLAYWRIGHT_MODULE ?? "playwright-core");
export const chromium = browserModule.chromium;
