package fixtures.comments;

/**
 * Tabs count as one indentation level each when the width
 * of a Javadoc line is measured.
 *
 * @param <T> the element type, described at some length so
 *     that it wraps
 */
public class JavadocTabs<T> {

	/**
	 * A member's Javadoc is indented by a tab, which stands
	 * for four columns at this width.
	 *
	 * @param value        the value
	 * @param anotherValue another value with a description
	 *     that wraps
	 * @return the value
	 */
	T pick(T value, T anotherValue) {
		return value;
	}

	static class Inner {

		/**
		 * A one-liner on a nested member that is too long
		 * once indented.
		 */
		void inner() {
		}
	}
}
