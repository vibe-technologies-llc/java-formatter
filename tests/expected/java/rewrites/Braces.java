package fixtures.rewrites;

public class Braces {

    long run(int x) {
        long result = 10L;

        if (x > 0) {
            result++;
        } else if (x < 0) {
            result--; // negative
        } else {
            result = 0;
        }
        for (int i = 0; i < x; i++) {
            result += i;
        }
        while (result > 100) {
            result /= 2;
        }
        do {
            result++;
        } while (result < 5);
        return result;
    }

    public static final synchronized void modifiers() {
    }
}
