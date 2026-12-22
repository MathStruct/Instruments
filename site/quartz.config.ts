import { siteConfig } from "./mathstruct/config"

// Theme, plugins and fixes come from the preset (https://github.com/MathStruct/quartz,
// mathstruct/config.ts), fetched by site/build.sh; this file only says what is particular
// to this repository.
export default siteConfig({
  pageTitle: "Instruments",
  baseUrl: "mathstruct.github.io/Instruments",
  locale: "en-US",
})
