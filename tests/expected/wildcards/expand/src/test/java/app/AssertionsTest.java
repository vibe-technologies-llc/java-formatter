package app;

import java.util.ArrayList;
import java.util.List;

import static org.lib.Assertions.*;

class AssertionsTest {

    List<String> names = new ArrayList<>();

    void check() {
        assertTrue(names.isEmpty());
    }
}
