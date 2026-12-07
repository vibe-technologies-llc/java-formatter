package fixtures.rewrites;

import java.io.IOException;

public class FinalCatch {

    @interface Marker {
    }

    int parse(String text) {
        try {
            return Integer.parseInt(text);
        } catch (final NumberFormatException e) {
            return -1;
        }
    }

    void either(Runnable action) throws Exception {
        try {
            action.run();
        } catch (final IllegalStateException | IllegalArgumentException e) {
            throw new Exception(e);
        }
    }

    void reassigned() {
        try {
            throw new IOException("x");
        } catch (IOException e) {
            e = new IOException("y");
            System.out.println(e);
        }
    }

    void annotated() {
        try {
            System.out.println("a");
        } catch (@Marker final RuntimeException failure) {
            System.out.println(failure);
        }
    }

    void alreadyFinal() {
        try {
            System.out.println("b");
        } catch (final RuntimeException failure) {
            System.out.println(failure);
        }
    }

    void nested() {
        Runnable task = () -> {
            try {
                System.out.println("c");
            } catch (final RuntimeException inner) {
                System.out.println(inner);
            }
        };

        task.run();
    }
}
