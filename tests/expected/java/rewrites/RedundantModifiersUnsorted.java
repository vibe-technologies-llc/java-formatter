package fixtures.rewrites;

public class RedundantModifiersUnsorted {

    interface Fields {

        int FIRST = 1;

        final
        // kept
        public int SECOND = 2;

        /** Documented. */
        int THIRD = 3;
    }

    interface Methods {

        void unsorted();

        @Deprecated
        abstract public @SuppressWarnings("unused") void annotated();

        static void kept() {
        }
    }

    static final class Closed {

        synchronized void locked() {
        }

        static void helper() {
        }
    }

    public final void open() {
    }
}
