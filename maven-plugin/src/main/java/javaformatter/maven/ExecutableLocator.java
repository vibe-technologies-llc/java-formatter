package javaformatter.maven;

import java.io.File;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

final class ExecutableLocator {
    static final String DEFAULT_NAME = "java-formatter";

    private static final String WINDOWS_SUFFIX = ".exe";

    private ExecutableLocator() {}

    static File locate(String executable, File baseDirectory) throws FormatterNotFoundException {
        List<File> candidates = candidates(executable, baseDirectory);

        return candidates
                .stream()
                .filter(file -> file.isFile() && file.canExecute())
                .findFirst()
                .orElseThrow(() -> new FormatterNotFoundException(executable, candidates));
    }

    private static List<File> candidates(String executable, File baseDirectory) {
        List<File> candidates = new ArrayList<>();

        if (isPath(executable)) {
            File file = new File(executable);

            candidates.add(file.isAbsolute() ? file : new File(baseDirectory, executable));
            return candidates;
        }

        for (File directory : searchDirectories()) {
            candidates.add(new File(directory, executable));
            if (isWindows()) {
                candidates.add(new File(directory, executable + WINDOWS_SUFFIX));
            }
        }
        return candidates;
    }

    private static boolean isPath(String executable) {
        return executable.contains("/") || executable.contains(File.separator);
    }

    private static List<File> searchDirectories() {
        List<File> directories = new ArrayList<>();
        String path = System.getenv("PATH");
        String cargoHome = System.getenv("CARGO_HOME");

        if (path != null) {
            for (String entry : path.split(File.pathSeparator)) {
                if (!entry.isEmpty()) {
                    directories.add(new File(entry));
                }
            }
        }
        if (cargoHome != null && !cargoHome.isEmpty()) {
            directories.add(new File(cargoHome, "bin"));
        }
        directories.add(new File(new File(System.getProperty("user.home"), ".cargo"), "bin"));
        return directories;
    }

    private static boolean isWindows() {
        return System.getProperty("os.name", "").toLowerCase(Locale.ROOT).contains("windows");
    }
}
