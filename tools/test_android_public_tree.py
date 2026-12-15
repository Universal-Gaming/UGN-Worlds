"""Original Android OS glue can be published; recovered game source stays private."""
import unittest

import check_public_tree


class AndroidSourceBoundary(unittest.TestCase):
    def test_only_the_reviewed_original_framework_sources_are_allowed(self):
        for name in ('MainActivity', 'GameActivity', 'ResourceArchive', 'AndroidIdentity',
                     'AndroidUpdates', 'AndroidGameIdentity', 'OnlineGameLaunchActivity'):
            path = f'android/app/src/main/java/com/ugnstudios/worlds/{name}.java'
            self.assertFalse(check_public_tree.prohibited(path))
            self.assertTrue(check_public_tree.prohibited(path.replace('.java', '.class')))
            self.assertTrue(check_public_tree.prohibited(path.replace('/main/', '/test/')))
            self.assertTrue(check_public_tree.prohibited(path.replace('/worlds/', '/worlds/nested/')))
        self.assertTrue(check_public_tree.prohibited('android/app/src/main/java/com/ugnstudios/worlds/Minecraft.java'))
        self.assertTrue(check_public_tree.prohibited('android/app/src/main/java/net/minecraft/MainActivity.java'))
        self.assertTrue(check_public_tree.prohibited('android/app/src/main/java/com/ugnstudios/worlds/game.jar'))

    def test_only_the_reviewed_original_test_sources_are_allowed(self):
        for name in ('AndroidUpdatesTest', 'ResourceArchiveTest', 'GameIdentityTest'):
            path = f'android/app/src/test/java/com/ugnstudios/worlds/{name}.java'
            self.assertFalse(check_public_tree.prohibited(path))
            self.assertTrue(check_public_tree.prohibited(path.replace('.java', '.class')))
            self.assertTrue(check_public_tree.prohibited(path.replace('/test/', '/main/')))
            self.assertTrue(check_public_tree.prohibited(path.replace('/worlds/', '/worlds/nested/')))
        self.assertTrue(check_public_tree.prohibited('android/app/src/test/java/com/ugnstudios/worlds/MinecraftTest.java'))
        self.assertTrue(check_public_tree.prohibited('android/app/src/test/java/net/minecraft/GameIdentityTest.java'))

    def test_private_and_recovered_inputs_remain_rejected(self):
        for path in ('.local/android/MainActivity.java', 'minecraft/client.jar',
                     'android/app/src/main/assets/client.jar', 'android/app/src/main/assets/horizon-data.bin',
                     'android/app/src/main/java/com/ugnstudios/worlds/nested/AndroidIdentity.java'):
            self.assertTrue(check_public_tree.prohibited(path), path)


if __name__ == '__main__':
    unittest.main()
