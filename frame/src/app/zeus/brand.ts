/** Replace the visual app brand, without changing upstream account/provider
 * identifiers, API endpoints, or translation keys owned by Zephium. */
export const zeusBrandLabel = (label: string): string => label.replaceAll("Zephium", "Zeus");
