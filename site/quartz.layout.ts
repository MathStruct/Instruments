import { siteLayout } from "./mathstruct/layout"

export const { sharedPageComponents, defaultContentPageLayout, defaultListPageLayout } =
  siteLayout({
    footerLinks: {
      GitHub: "https://github.com/DanielBoigk/Instruments",
    },
    // search only this vault, not other sites
    searchSites: [],
    // math𝄞struct above the title, linking to the Instruments pages on mathstruct.org
    wordmarkStyle: "clef",
    wordmarkHref: "https://mathstruct.org/instruments/",
  })
