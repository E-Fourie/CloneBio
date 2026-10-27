// Apple Silicon will not launch an unsigned app, so give the macOS build an ad-hoc
// signature. This is not a paid certificate; users still see the one-time
// "unidentified developer" prompt described in the User Guide (Help > Installing and first launch).
const { execFileSync } = require('node:child_process');
const path = require('node:path');
exports.default = async function (context) {
  if (context.electronPlatformName !== 'darwin') return;
  const app = path.join(context.appOutDir, context.packager.appInfo.productFilename + '.app');
  execFileSync('codesign', ['--force', '--deep', '--sign', '-', app], { stdio: 'inherit' });
};
