def git(String... arguments) {
    def command = ["git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main"] + arguments.toList()
    def builder = new ProcessBuilder(command).directory(basedir).redirectErrorStream(true)

    builder.environment().put("GIT_CONFIG_GLOBAL", "/dev/null")
    builder.environment().put("GIT_CONFIG_NOSYSTEM", "1")

    def process = builder.start()
    def output = process.inputStream.getText("UTF-8")

    assert process.waitFor() == 0 : "git ${arguments.toList()} failed: ${output}"
}

git("init")
git("add", "-A")
git("commit", "-m", "initial")
git("branch", "base")

new File(basedir, "src/main/java/demo/Other.java").setText("""package demo;
public class Other{public static void main(String[] args){int x=1;System.out.println(x);}}
""", "UTF-8")

git("add", "-A")
git("commit", "-m", "add other")
