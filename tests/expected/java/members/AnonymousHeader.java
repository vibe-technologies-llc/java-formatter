package fixtures.members;

public class AnonymousHeader {
    Runnable task = new Runnable() {

        @Override
        public void run() {
        }
    };

    enum Mode {
        ON {

            int weight() {
                return 1;
            }
        };

        int weight() {
            return 0;
        }
    }
}
