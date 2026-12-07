package app;

import java.util.*;

import static org.lib.Assertions.*;

class AssertionsTest {

    List<String> names = new ArrayList<>();

    void check() {
        assertTrue(names.isEmpty());
    }
}
