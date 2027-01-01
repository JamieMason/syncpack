const endsSentence = /[.?!…]$/;

/** Describe a page's social image, which shows its title above its summary. */
export const describeCard = (title: string, summary: string) =>
  `${endsSentence.test(title) ? title : `${title}.`} ${summary}`;
